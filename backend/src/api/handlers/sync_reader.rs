use super::*;
use crate::{
    infra::{
        reader_bookmark_store::ReaderBookmarkStore, reader_progress_store::ReaderProgressStore,
        sync_store::SyncMutation,
    },
    models::{
        book_wiki::{ReaderFileProgress, ReaderProgressState},
        reader_bookmark::BookmarkWrite,
        sync::{SyncBase, SyncCommand, SyncEntityChange, SyncIdentity, SyncReceipt},
    },
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReaderPage {
    identity: SyncIdentity,
    device_id: String,
    after: String,
}

fn invalid() -> SkerryError {
    failure("VALIDATION_FAILED", "阅读同步参数无效")
}

pub(super) async fn pull(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Json<Value>, SkerryError> {
    pull_collection(ctx, headers, bytes, false).await
}

pub(super) async fn pull_shelf(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Json<Value>, SkerryError> {
    pull_collection(ctx, headers, bytes, true).await
}

async fn pull_collection(
    ctx: Arc<AppContext>,
    headers: HeaderMap,
    bytes: Bytes,
    shelf: bool,
) -> Result<Json<Value>, SkerryError> {
    guard(&headers)?;
    let req = body::<ReaderPage>(bytes)?;
    let after = req
        .after
        .parse::<i64>()
        .ok()
        .filter(|n| *n >= 0 && n.to_string() == req.after)
        .ok_or_else(invalid)?;
    run(move || read_page(&ctx, req, after, shelf)).await
}

fn read_page(
    ctx: &AppContext,
    req: ReaderPage,
    after: i64,
    shelf: bool,
) -> Result<Value, SkerryError> {
    SyncFeedStore::new(ctx.db.clone()).verify_session(&SyncSession {
        identity: req.identity.clone(),
        device_id: req.device_id,
    })?;
    if shelf {
        crate::infra::book_wiki_store::BookWikiStore::new(ctx.db.clone())
            .ensure_reader_books_migrated()?;
    }
    ctx.db.with_connection(|conn| {
        SyncStore::verify_identity(conn, &req.identity)?;
        let sql=if shelf {
            "SELECT seq,'reader_book',book_id,seq,payload FROM sync_shelf_versions v
             WHERE seq>? AND NOT EXISTS(SELECT 1 FROM sync_shelf_versions n WHERE n.book_id=v.book_id AND n.seq>v.seq)
             ORDER BY seq LIMIT 51"
        } else {
            "SELECT seq,kind,entity_id,COALESCE(revision,seq),payload
             FROM sync_reader_heads WHERE seq>? ORDER BY seq LIMIT 51"
        };
        let mut query=conn.prepare(sql)?;
        let mut rows = query.query([after])?;
        let mut changes = Vec::new();
        let mut size = 0;
        let mut cursor = after;
        let mut more = false;
        while let Some(row) = rows.next()? {
            let raw: Option<String> = row.get(4)?;
            size += raw.as_ref().map_or(0, String::len);
            if changes.len() == 50 || (!changes.is_empty() && size > 800_000) {
                more = true;
                break;
            }
            cursor = row.get(0)?;
            changes.push(SyncEntityChange {
                kind: row.get(1)?,
                entity_id: row.get(2)?,
                revision: row.get(3)?,
                deleted: raw.is_none(),
                payload: serde_json::from_str(raw.as_deref().unwrap_or("null"))
                    .map_err(|e| SkerryError::Internal(e.to_string()))?,
            });
        }
        Ok(json!({
            "identity": req.identity,
            "changes": changes,
            "next_cursor": cursor.to_string(),
            "has_more": more
        }))
    })
}

pub(super) async fn push(
    ctx: Arc<AppContext>,
    identity: SyncIdentity,
    device: String,
    op: SyncCommand,
) -> Result<SyncReceipt, SkerryError> {
    run(move || {
        SyncStore::new(ctx.db.clone()).apply(&identity, &device, &op, |conn| {
            let shelf = op.kind.starts_with("reader.book.");
            if !shelf && op.preconditions != json!({}) {
                return Err(invalid());
            }
            let change = if shelf {
                edit_shelf(conn, &identity, &device, &op)
            } else if op.kind == "reader.position.record" {
                position(conn, &device, &op)
            } else {
                bookmark(conn, &identity, &device, &op)
            }
            .map_err(|err| match err {
                SkerryError::KnowledgeConflict(msg) => failure("CONFLICT", msg),
                SkerryError::KnowledgeNotFound(_) => {
                    failure("ENTITY_DELETED", "书籍已移除，已保留本机记录")
                }
                SkerryError::KnowledgeValidation(msg) => failure("VALIDATION_FAILED", msg),
                other => other,
            })?;
            Ok(SyncMutation {
                changes: vec![change],
                result: json!({}),
            })
        })
    })
    .await
    .map(|v| v.0)
}

fn bookmark(
    conn: &Connection,
    identity: &SyncIdentity,
    device: &str,
    op: &SyncCommand,
) -> Result<SyncEntityChange, SkerryError> {
    let id = &op.entity_id;
    validate_uuid(id)?;
    if op.aggregate_id != format!("bookmark:{id}") {
        return Err(invalid());
    }
    let revision = match &op.base {
        None if op.kind == "reader.bookmark.create" => {
            if conn.query_row("SELECT EXISTS(SELECT 1 FROM sync_reader_heads WHERE kind='reader_bookmark' AND entity_id=?)",[id],|r|r.get::<_,bool>(0))? {
                return Err(failure("CONFLICT","书签编号已使用"));
            }
            None
        }
        Some(SyncBase::Revision { server_revision }) => Some(*server_revision as i64),
        Some(SyncBase::Operation { operation_id }) => {
            let (_, prior) = SyncStore::read_receipt(conn, identity, device, operation_id)?
                .ok_or_else(invalid)?;
            Some(
                prior
                    .canonical_changes
                    .iter()
                    .find(|c| c.kind == "reader_bookmark" && c.entity_id == *id && !c.deleted)
                    .ok_or_else(invalid)?
                    .revision,
            )
        }
        _ => return Err(invalid()),
    };
    let deleted = op.kind == "reader.bookmark.delete";
    let (version, payload) = if deleted {
        let book = op.patch["book_id"].as_str().ok_or_else(invalid)?;
        if op.patch != json!({"book_id":book}) {
            return Err(invalid());
        }
        let base = revision.ok_or_else(invalid)?;
        ReaderBookmarkStore::delete_in(conn, book, id, base)?;
        (base + 1, Value::Null)
    } else {
        let mut draft: BookmarkWrite =
            serde_json::from_value(op.patch.clone()).map_err(|_| invalid())?;
        if draft.id.is_some()
            || draft.revision.is_some()
            || (op.kind == "reader.bookmark.update") != revision.is_some()
        {
            return Err(invalid());
        }
        draft.id = revision.map(|_| id.clone());
        draft.revision = revision;
        let saved = ReaderBookmarkStore::save_in(conn, draft, Some(id.clone()))?;
        (saved.revision, json!(saved))
    };
    Ok(SyncEntityChange {
        kind: "reader_bookmark".into(),
        entity_id: id.clone(),
        revision: version,
        deleted,
        payload,
    })
}

#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Position {
    book_id: String,
    device_id: String,
    session_id: String,
    device_seq: i64,
    observed: i64,
    file: String,
    progress: ReaderFileProgress,
}
fn position(
    conn: &Connection,
    device: &str,
    op: &SyncCommand,
) -> Result<SyncEntityChange, SkerryError> {
    let mut pos: Position = serde_json::from_value(op.patch.clone()).map_err(|_| invalid())?;
    validate_uuid(&pos.session_id)?;
    let book = &pos.book_id;
    if op.base.is_some()
        || pos.device_id != device
        || op.entity_id != format!("{device}:{book}")
        || op.aggregate_id != format!("position:{book}")
        || pos.device_seq < 1
        || pos.observed < 0
    {
        return Err(invalid());
    }
    let last:Option<i64>=conn.query_row("SELECT json_extract(payload,'$.device_seq') FROM sync_reader_heads WHERE kind='reader_position' AND entity_id=?",[&op.entity_id],|r|r.get(0)).optional()?;
    if last.is_some_and(|v| v >= pos.device_seq) {
        return Err(failure("CONFLICT", "设备位置序号过期"));
    }
    let latest: i64 = conn.query_row(
        "SELECT COALESCE(MAX(seq),0) FROM sync_reader_heads",
        [],
        |r| r.get(0),
    )?;
    if pos.observed > latest {
        return Err(invalid());
    }
    // Project only if the active reader observed the previous shared position.
    // A late, concurrent reading is retained under its own device identity.
    let project:bool=conn.query_row("SELECT NOT EXISTS(SELECT 1 FROM sync_reader_heads WHERE kind='reader_position' AND book_id=? AND projected=1 AND entity_id<>? AND seq>?)",params![book,op.entity_id,pos.observed],|r|r.get(0))?;
    let now = chrono::Utc::now().timestamp_millis();
    pos.progress.updated_at = now;
    let state = ReaderProgressState {
        last_file: pos.file.clone(),
        last_read_at: now,
        by_file: [(pos.file.clone(), pos.progress.clone())].into(),
    };
    if project {
        conn.execute("INSERT INTO sync_reader_projecting VALUES(?)", [book])?;
    }
    ReaderProgressStore::save_in(conn, book, state, project, true)?;
    if project {
        conn.execute("DELETE FROM sync_reader_projecting WHERE book_id=?", [book])?;
    }
    let payload = json!(pos);
    conn.execute("INSERT OR REPLACE INTO sync_reader_heads(kind,entity_id,book_id,payload,projected) VALUES('reader_position',?,?,?,?)",params![op.entity_id,book,payload.to_string(),project])?;
    Ok(SyncEntityChange {
        kind: "reader_position".into(),
        entity_id: op.entity_id.clone(),
        revision: conn.last_insert_rowid(),
        deleted: false,
        payload,
    })
}

fn shelf_conflict() -> SkerryError {
    failure("CONFLICT", "书籍信息已更改，请核对本机与电脑版本")
}

fn shelf_head(conn: &Connection, id: &str) -> Result<(i64, Value), SkerryError> {
    let (seq, row): (i64, String) = conn
        .query_row(
            "SELECT seq,payload FROM sync_shelf_versions WHERE book_id=? ORDER BY seq DESC LIMIT 1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(shelf_conflict)?;
    Ok((
        seq,
        serde_json::from_str(&row).map_err(|e| SkerryError::Internal(e.to_string()))?,
    ))
}

// Only explicit metadata fields may be merged. An edit never moves a path,
// restores a book or writes reading state. A removal checks every field.
fn edit_shelf(
    conn: &Connection,
    identity: &SyncIdentity,
    device: &str,
    op: &SyncCommand,
) -> Result<SyncEntityChange, SkerryError> {
    let id = &op.entity_id;
    let remove = op.kind == "reader.book.remove";
    if op.aggregate_id != format!("book:{id}") || id.len() > 200 {
        return Err(invalid());
    }
    let base = match op.base.as_ref().ok_or_else(invalid)? {
        SyncBase::Revision { server_revision } => *server_revision as i64,
        SyncBase::Operation { operation_id } => {
            let (_, receipt) = SyncStore::read_receipt(conn, identity, device, operation_id)?
                .ok_or_else(invalid)?;
            receipt
                .canonical_changes
                .iter()
                .find(|c| c.kind == "reader_book" && c.entity_id == *id)
                .ok_or_else(invalid)?
                .revision
        }
    };
    let (seq, mut current) = shelf_head(conn, id)?;
    if current["removed"] == true {
        return Err(failure("ENTITY_DELETED", "书籍已移除，已保留本机记录"));
    }
    let old: String = conn
        .query_row(
            "SELECT payload FROM sync_shelf_versions WHERE book_id=? AND seq=?",
            params![id, base],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(shelf_conflict)?;
    let original: Value = serde_json::from_str(&old).map_err(|_| invalid())?;
    if original["removed"]!=false || original["path"]!=current["path"] || original["kind"]!=current["kind"] ||
        conn.query_row("SELECT EXISTS(SELECT 1 FROM sync_shelf_versions WHERE book_id=? AND seq>? AND json_extract(payload,'$.removed')=1)",params![id,base],|r|r.get::<_,bool>(0))? {
        return Err(shelf_conflict());
    }
    let patch = op.patch.as_object().ok_or_else(invalid)?;
    let fields = ["name", "category", "description"];
    if remove != patch.is_empty() || patch.keys().any(|k| !fields.contains(&k.as_str())) {
        return Err(invalid());
    }
    let mut expected = json!({"path":original["path"],"kind":original["kind"]});
    for field in fields {
        if remove || patch.contains_key(field) {
            expected[field] = original[field].clone();
        }
        if let Some(new) = patch.get(field) {
            let value = new.as_str().ok_or_else(invalid)?;
            if value.len() > if field == "description" { 65536 } else { 1024 }
                || value.contains('\0')
                || (field == "name" && value.trim().is_empty())
            {
                return Err(invalid());
            }
            if current[field] != original[field] && current[field] != *new {
                return Err(shelf_conflict());
            }
            current[field] = new.clone();
        }
    }
    // The preceding receipt may already have merged an independent remote edit
    // that the user did not see when preparing a dependent offline command.
    if op.preconditions != expected || (remove && base != seq) {
        return Err(shelf_conflict());
    }
    let now = chrono::Utc::now().to_rfc3339();
    let changed = if remove {
        conn.execute("UPDATE reader_books SET shelf_state='removed',removed_at=?1,updated_at=?1,revision=revision+1 WHERE id=?2 AND shelf_state='active'",params![now,id])?
    } else {
        conn.execute("UPDATE reader_books SET name=?,category=?,description=?,updated_at=?,revision=revision+1 WHERE id=? AND shelf_state='active'",
            params![current["name"].as_str(),current["category"].as_str(),current["description"].as_str(),now,id])?
    };
    if changed != 1 {
        return Err(shelf_conflict());
    }
    let (revision, payload) = shelf_head(conn, id)?;
    Ok(SyncEntityChange {
        kind: "reader_book".into(),
        entity_id: id.clone(),
        revision,
        deleted: false,
        payload,
    })
}
