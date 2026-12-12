//! Preserve the date of an offline capture, and merge only demonstrably independent edits.
use super::*;
use crate::infra::sync_store::{SyncMutation, SyncStore};
use crate::models::sync::{
    failure, validate_uuid, SyncBase, SyncCommand, SyncEntityChange, SyncIdentity, SyncReceipt,
};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};

fn conflict() -> SkerryError {
    failure("CONFLICT", "小记已有其他修改，请核对两份内容")
}
fn invalid() -> SkerryError {
    failure("VALIDATION_FAILED", "小记字段或版本无效")
}

fn choose<T: PartialEq + Clone>(base: &T, local: T, remote: &T) -> Result<T, SkerryError> {
    if base == &local {
        Ok(remote.clone())
    } else if base == remote || &local == remote {
        Ok(local)
    } else {
        Err(conflict())
    }
}
// References have stable identities. Preserve each side's independent removals and
// insertions, ordering concurrent inserts in the same gap server-first. Divergent
// reorders, ambiguous duplicate identities and competing placements need a choice.
fn merge_refs(
    base: &Vec<String>,
    local: Vec<String>,
    remote: &Vec<String>,
) -> Result<Vec<String>, SkerryError> {
    if &local == base || remote == base || &local == remote {
        return choose(base, local, remote);
    }
    for side in [base, remote, &local] {
        if side.len() > 30
            || side.iter().collect::<std::collections::HashSet<_>>().len() != side.len()
        {
            return Err(conflict());
        }
        if !side
            .iter()
            .filter(|item| base.contains(item))
            .eq(base.iter().filter(|item| side.contains(item)))
        {
            return Err(conflict());
        }
    }
    if local
        .iter()
        .any(|item| !base.contains(item) && remote.contains(item))
    {
        return Err(conflict());
    }
    let mut result: Vec<String> = remote
        .iter()
        .filter(|item| !base.contains(item) || local.contains(item))
        .cloned()
        .collect();
    for (i, item) in local.iter().enumerate() {
        if base.contains(item) {
            continue;
        }
        let next = local[i + 1..]
            .iter()
            .find_map(|target| result.iter().position(|current| current == target));
        result.insert(next.unwrap_or(result.len()), item.clone());
    }
    Ok(result)
}

fn splice<'a>(base: &[&str], side: &[&'a str]) -> (usize, usize, Vec<&'a str>) {
    let start = base.iter().zip(side).take_while(|(a, b)| a == b).count();
    let suffix = base[start..]
        .iter()
        .rev()
        .zip(side[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (
        start,
        base.len() - suffix,
        side[start..side.len() - suffix].to_vec(),
    )
}
fn text_merge(base: &String, local: String, remote: &String) -> Result<String, SkerryError> {
    if local == *base || base == remote || local == *remote {
        return choose(base, local, remote);
    }
    if [base, &local, remote]
        .iter()
        .any(|s| s.contains("```") || s.contains("$$") || s.contains("~~~"))
    {
        return Err(conflict());
    }
    let mut lines: Vec<_> = base.split_inclusive('\n').collect();
    let mut a = splice(&lines, &local.split_inclusive('\n').collect::<Vec<_>>());
    let mut b = splice(&lines, &remote.split_inclusive('\n').collect::<Vec<_>>());
    if a.0 > b.0 {
        std::mem::swap(&mut a, &mut b)
    }
    if a.0 == b.0 || a.1 > b.0 {
        return Err(conflict());
    }
    lines.splice(b.0..b.1, b.2);
    lines.splice(a.0..a.1, a.2);
    Ok(lines.concat())
}

fn snapshot(
    conn: &Connection,
    id: &str,
    revision: Option<i64>,
) -> Result<Option<Value>, SkerryError> {
    let raw: Option<Option<String>> = conn
        .query_row(
            "SELECT payload FROM sync_memo_versions
         WHERE memo_id=?1 AND (?2 IS NULL OR revision=?2) ORDER BY revision DESC LIMIT 1",
            params![id, revision],
            |r| r.get(0),
        )
        .optional()?;
    raw.map(|s| {
        serde_json::from_str(s.as_deref().unwrap_or("null"))
            .map_err(|e| SkerryError::Internal(e.to_string()))
    })
    .transpose()
}
fn baseline(
    conn: &Connection,
    identity: &SyncIdentity,
    device: &str,
    op: &SyncCommand,
) -> Result<(i64, Value), SkerryError> {
    match op.base.as_ref().ok_or_else(invalid)? {
        SyncBase::Revision { server_revision } => {
            let rev = *server_revision as i64;
            Ok((
                rev,
                snapshot(conn, &op.entity_id, Some(rev))?.ok_or_else(conflict)?,
            ))
        }
        SyncBase::Operation { operation_id } => {
            let (_, receipt) = SyncStore::read_receipt(conn, identity, device, operation_id)?
                .ok_or_else(conflict)?;
            // A queued successor was edited against the submitted text, before any server merge.
            if receipt
                .canonical_changes
                .first()
                .is_none_or(|c| c.kind != "memo" || c.entity_id != op.entity_id || c.deleted)
            {
                return Err(invalid());
            }
            Ok((receipt.server_revision, receipt.result["submitted"].clone()))
        }
    }
}

impl MemoManager {
    pub async fn push_sync(
        &self,
        identity: &SyncIdentity,
        device: &str,
        op: &SyncCommand,
    ) -> Result<SyncReceipt, SkerryError> {
        let _guard = self.images.mutation.lock().await;
        // asset() needs its own DB read. Resolve under the image lock before entering apply().
        let available: Vec<String> = op.patch["images"]
            .as_array()
            .into_iter()
            .flatten()
            .take(9)
            .filter_map(Value::as_str)
            .filter(|s| self.images.asset(s).is_ok())
            .map(String::from)
            .collect();
        let receipt = SyncStore::new(self.db.clone()).apply(identity, device, op, |conn| {
            self.apply_sync(conn, identity, device, op, available)
        })?;
        if op.kind != "memo.create" {
            if let Err(e) = self.images.collect_locked().await {
                tracing::warn!("小记已提交，图片清理稍后重试 {e}")
            }
        }
        Ok(receipt)
    }
    fn apply_sync(
        &self,
        conn: &Connection,
        identity: &SyncIdentity,
        device: &str,
        op: &SyncCommand,
        available: Vec<String>,
    ) -> Result<SyncMutation, SkerryError> {
        let id = &op.entity_id;
        let create = op.kind == "memo.create";
        let delete = op.kind == "memo.delete";
        if op.aggregate_id != format!("memo:{id}")
            || op.preconditions != json!({})
            || create != op.base.is_none()
        {
            return Err(invalid());
        }
        let current = snapshot(conn, id, None)?;
        if current.as_ref().is_some_and(Value::is_null) {
            return Err(failure("ENTITY_DELETED", "小记已删除"));
        }
        let old: Option<Memo> = current
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| conflict())?;
        let revision = old.as_ref().map_or(1, |m| m.revision + 1);
        if create {
            validate_uuid(id)?;
            if old.is_some() {
                return Err(conflict());
            }
        }
        let base = if create {
            None
        } else {
            Some(baseline(conn, identity, device, op)?)
        };
        if delete {
            let original = old.as_ref().ok_or_else(conflict)?;
            let (rev, b) = base.ok_or_else(invalid)?;
            if op.patch != json!({}) {
                return Err(invalid());
            }
            if rev != original.revision
                || b["content"] != original.content
                || b["tags"] != json!(original.tags)
                || b["images"] != json!(original.images)
            {
                return Err(conflict());
            }
            if conn.execute(
                "DELETE FROM memos WHERE id=?1 AND revision=?2",
                params![id, rev],
            )? != 1
            {
                return Err(conflict());
            }
            queue_old_images(conn, original)?;
        } else {
            let mut patch = op.patch.clone();
            let date = if create {
                let raw = patch
                    .as_object_mut()
                    .and_then(|v| v.remove("date"))
                    .ok_or_else(invalid)?;
                Some(
                    raw.as_str()
                        .ok_or_else(invalid)?
                        .parse::<chrono::NaiveDate>()
                        .map_err(|_| invalid())?
                        .to_string(),
                )
            } else {
                None
            };
            let mut draft: MemoCreateRequest =
                serde_json::from_value(patch.clone()).map_err(|_| invalid())?;
            if draft.images.len() > 9
                || draft.tags.len() > 30
                || draft.content.len() > 100_000
                || patch != json!({"content":draft.content,"tags":draft.tags,"images":draft.images})
            {
                return Err(invalid());
            }
            let base_revision_changed = base.as_ref().is_some_and(|(r, _)| *r != revision - 1);
            if let Some((_, b)) = base {
                let ancestor: MemoCreateRequest =
                    serde_json::from_value(b).map_err(|_| conflict())?;
                let original = old.as_ref().ok_or_else(conflict)?;
                draft.content = text_merge(&ancestor.content, draft.content, &original.content)?;
                draft.tags = merge_refs(&ancestor.tags, draft.tags, &original.tags)?;
                draft.images = merge_refs(&ancestor.images, draft.images, &original.images)?;
            }
            let mut known = available;
            if let Some(m) = &old {
                known.extend_from_slice(&m.images)
            }
            if draft.images.iter().any(|i| !known.contains(i)) {
                return Err(failure("DEPENDENCY_PENDING", "原图尚未上传"));
            }
            if draft.images.len() > 9 || draft.tags.len() > 30 || draft.content.len() > 100_000 {
                return Err(if base_revision_changed {
                    conflict()
                } else {
                    invalid()
                });
            }
            self.validate(&draft, &known).map_err(|_| invalid())?;
            let updated = if let Some(m) = old {
                let count = conn.execute(
                    "UPDATE memos SET content=?1,images=?2,tags=?3,revision=revision+1
                         WHERE id=?4 AND revision=?5",
                    params![
                        draft.content,
                        json(&draft.images)?,
                        json(&draft.tags)?,
                        id,
                        m.revision
                    ],
                )?;
                if count != 1 {
                    return Err(conflict());
                }
                queue_old_images(conn, &m)?;
                Memo {
                    revision,
                    content: draft.content,
                    tags: draft.tags,
                    images: draft.images,
                    ..m
                }
            } else {
                let stamp = chrono::DateTime::parse_from_rfc3339(&op.client_time)
                    .map_err(|_| invalid())?
                    .with_timezone(&Utc);
                let day = date.ok_or_else(invalid)?;
                conn.execute(
                        "INSERT INTO memos(id,timestamp,date,content,images,tags,file_path,created_at,revision)
                         VALUES(?1,?2,?3,?4,?5,?6,'',?2,1)",
                        params![id,stamp.to_rfc3339(),day,draft.content,json(&draft.images)?,json(&draft.tags)?]
                    )?;
                Memo {
                    id: id.clone(),
                    date: day,
                    timestamp: stamp,
                    created_at: stamp,
                    revision,
                    content: draft.content,
                    tags: draft.tags,
                    images: draft.images,
                    file_path: String::new(),
                }
            };
            publish_references(conn, &updated)?;
        }
        let payload = snapshot(conn, id, Some(revision))?.ok_or_else(conflict)?;
        Ok(SyncMutation {
            changes: vec![SyncEntityChange {
                kind: "memo".into(),
                entity_id: id.clone(),
                revision,
                deleted: delete,
                payload,
            }],
            result: json!({"submitted":op.patch}),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refs(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn memo_merge_keeps_independent_insertions_and_never_revives_removed_images() {
        let base = refs(&["a", "b", "c"]);
        assert_eq!(
            merge_refs(
                &base,
                refs(&["a", "c", "local"]),
                &refs(&["a", "remote", "b", "c"])
            )
            .unwrap(),
            ["a", "remote", "c", "local"]
        );
        assert_eq!(
            merge_refs(
                &base,
                refs(&["a", "b", "c", "new"]),
                &refs(&["a", "b", "c", "other"])
            )
            .unwrap(),
            ["a", "b", "c", "other", "new"]
        );
        assert!(merge_refs(&base, refs(&["c", "a", "b"]), &refs(&["b", "a", "c"])).is_err());
        assert!(merge_refs(&base, refs(&["a", "a", "b"]), &refs(&["b", "c"])).is_err());
    }

    #[test]
    fn memo_merge_conflicts_on_overlapping_lines_or_structured_blocks() {
        assert!(text_merge(&"a\nb".into(), "a\nB".into(), &"a\nC".into()).is_err());
        assert!(text_merge(
            &"$$\nx\ny\n$$".into(),
            "$$\nX\ny\n$$".into(),
            &"$$\nx\nY\n$$".into()
        )
        .is_err());
    }
}
