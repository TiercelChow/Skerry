//! Task sync writes reuse the online domain rules inside the receipt transaction.
use super::service::{
    append_progress, append_subtask, apply_archive, apply_field_patch, apply_move, apply_status,
    version_token, ProgressDraft, TaskService,
};
use crate::{
    error::SkerryError,
    infra::{
        sqlite_store::SqliteStore,
        sync_feed::prepare_task_changes,
        sync_store::{SyncMutation, SyncStore},
        task_index_store::{load_document_with_connection, replace_document_with_connection},
    },
    models::{
        sync::{failure, validate_uuid, SyncBase, SyncCommand, SyncIdentity, SyncReceipt},
        task::{
            ArchiveTaskRequest, DocumentVersion, MoveSubtaskRequest, TaskCreateRequest,
            TaskDocument, TaskPatch, TaskRole, TaskStatusRequest,
        },
    },
};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use uuid::Uuid;

pub async fn push_task_command(
    service: Arc<TaskService>,
    db: Arc<SqliteStore>,
    identity: SyncIdentity,
    device: String,
    command: SyncCommand,
) -> Result<SyncReceipt, SkerryError> {
    let lock = service.aggregate_lock(&command.aggregate_id)?;
    let guard = lock.lock_owned().await;
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        SyncStore::new(db).apply(&identity, &device, &command, |conn| {
            apply_command(conn, &service, &identity, &device, &command)
        })
    })
    .await
    .map_err(|e| SkerryError::Internal(format!("任务同步执行失败: {e}")))?
}

fn invalid(detail: impl Into<String>) -> SkerryError {
    failure("VALIDATION_FAILED", detail)
}

fn check_aggregate(path: &str, op: &SyncCommand) -> Result<(), SkerryError> {
    if hex::encode(Sha256::digest(path.as_bytes())) != op.aggregate_id {
        return Err(invalid("任务不属于指定聚合"));
    }
    Ok(())
}

fn ensure_unused(conn: &Connection, id: &str) -> Result<(), SkerryError> {
    // Include pre-sync task rows: a legacy database can have no entity heads yet.
    let used: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM task_nodes WHERE id=?1)
        OR EXISTS(SELECT 1 FROM task_progress WHERE id=?1)",
        [id],
        |r| r.get(0),
    )?;
    if used {
        return Err(failure("CONFLICT", "任务或进展编号已被占用"));
    }
    Ok(())
}

fn apply_command(
    conn: &Connection,
    service: &TaskService,
    identity: &SyncIdentity,
    device: &str,
    op: &SyncCommand,
) -> Result<SyncMutation, SkerryError> {
    if !matches!(
        op.kind.as_str(),
        "task.create"
            | "task.add_subtask"
            | "task.add_progress"
            | "task.update"
            | "task.set_status"
            | "task.archive"
            | "task.move"
    ) {
        return Err(failure("COMMAND_UNSUPPORTED", "当前尚未开放此同步命令"));
    }
    let id = parse_id(&op.entity_id)?;
    let creating = matches!(
        op.kind.as_str(),
        "task.create" | "task.add_subtask" | "task.add_progress"
    );
    if creating && op.preconditions != json!({}) {
        return Err(invalid("新增操作不接受字段前置条件"));
    }
    if op.kind == "task.create" {
        if op.base.is_some() || !op.depends_on.is_empty() {
            return Err(invalid("根任务不能指定已有基线或依赖"));
        }
        let fields = create_fields(op)?;
        let (path, document) = service.new_document(id, fields)?;
        check_aggregate(&path, op)?;
        ensure_unused(conn, &op.entity_id)?;
        if load_document_with_connection(conn, &path)?.is_some() {
            return Err(failure("CONFLICT", "任务文档已存在"));
        }
        return save(conn, &path, None, &document, id);
    }
    let task_id = match op.kind.as_str() {
        "task.add_subtask" => parse_id(op.patch["parent_id"].as_str().unwrap_or_default())?,
        "task.add_progress" => parse_id(op.patch["task_id"].as_str().unwrap_or_default())?,
        _ => id,
    };
    let row:Option<(String,String)>=conn.query_row(
        "SELECT d.path,d.content_hash FROM task_nodes n JOIN task_documents d ON d.path=n.storage_path WHERE n.id=?1",
        [task_id.to_string()],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
    let (path, old_hash) = row.ok_or_else(|| failure("ENTITY_DELETED", "所属任务已不存在"))?;
    check_aggregate(&path, op)?;
    let before = load_document_with_connection(conn, &path)?
        .ok_or_else(|| failure("ENTITY_DELETED", "任务文档已不存在"))?;
    check_base(
        conn,
        identity,
        device,
        op,
        &task_id.to_string(),
        before.revision,
    )?;
    let next = before
        .revision
        .checked_add(1)
        .filter(|n| *n <= 9_007_199_254_740_991)
        .ok_or_else(|| failure("LIMIT_EXCEEDED", "任务版本超过上限"))?;
    let mut document = before.clone();
    let now = chrono::Utc::now();
    if creating {
        ensure_unused(conn, &op.entity_id)?;
    }
    match op.kind.as_str() {
        "task.add_subtask" => {
            append_subtask(&mut document, task_id, id, create_fields(op)?, now, next)?
        }
        "task.add_progress" => {
            let fields: ProgressFields =
                serde_json::from_value(op.patch.clone()).map_err(|e| invalid(e.to_string()))?;
            let recorded_at = chrono::DateTime::parse_from_rfc3339(&op.client_time)
                .map_err(|e| invalid(e.to_string()))?
                .to_utc();
            append_progress(
                &mut document,
                ProgressDraft {
                    id,
                    task_id: fields.task_id,
                    note: fields.note,
                    percent_after: fields.percent_after,
                    recorded_at,
                },
                now,
                next,
            )?;
        }
        "task.set_status" | "task.move" | "task.archive" => {
            let version = DocumentVersion {
                revision: before.revision,
                content_hash: old_hash.clone(),
            };
            apply_action(&mut document, op, id, version, now, next)?;
        }
        _ => apply_field_patch(
            &mut document,
            id,
            validated_patch(&before, id, op)?,
            now,
            next,
        )?,
    }
    document.revision = next;
    let focus = if op.kind == "task.add_progress" {
        task_id
    } else {
        id
    };
    save(conn, &path, Some((&before, &old_hash)), &document, focus)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ProgressFields {
    task_id: Uuid,
    note: String,
    percent_after: Option<u8>,
}

fn parse_id(raw: &str) -> Result<Uuid, SkerryError> {
    validate_uuid(raw)?;
    Uuid::parse_str(raw).map_err(|e| invalid(e.to_string()))
}

fn create_fields(op: &SyncCommand) -> Result<TaskCreateRequest, SkerryError> {
    let mut fields = op.patch.clone();
    let map = fields
        .as_object_mut()
        .ok_or_else(|| invalid("任务字段无效"))?;
    if op.kind == "task.add_subtask" {
        map.remove("parent_id");
        if map.insert("kind".into(), json!("long")).is_some() {
            return Err(invalid("子任务不能指定类型"));
        }
    }
    if map.keys().any(|k| {
        !matches!(
            k.as_str(),
            "kind" | "title" | "description" | "start_date" | "end_date" | "importance"
        )
    }) {
        return Err(invalid("新增任务包含未知字段"));
    }
    serde_json::from_value(fields).map_err(|e| invalid(e.to_string()))
}

fn check_base(
    conn: &Connection,
    identity: &SyncIdentity,
    device: &str,
    op: &SyncCommand,
    task_id: &str,
    fallback: i64,
) -> Result<(), SkerryError> {
    let current:i64=conn.query_row(
        "SELECT revision FROM sync_entity_heads WHERE dataset_id=?1 AND generation=?2 AND kind='task' AND entity_id=?3",
        params![identity.dataset_id,identity.generation,task_id],|r|r.get(0)).optional()?.unwrap_or(fallback);
    let base = match &op.base {
        Some(SyncBase::Revision { server_revision }) => *server_revision as i64,
        Some(SyncBase::Operation { operation_id }) => {
            let text:String=conn.query_row("SELECT receipt_json FROM sync_operation_receipts WHERE dataset_id=?1 AND generation=?2 AND device_id=?3 AND operation_id=?4",params![identity.dataset_id,identity.generation,device,operation_id],|r|r.get(0))?;
            let receipt: SyncReceipt =
                serde_json::from_str(&text).map_err(|e| SkerryError::Internal(e.to_string()))?;
            receipt
                .canonical_changes
                .iter()
                .find(|c| c.kind == "task" && c.entity_id == task_id && !c.deleted)
                .map(|c| c.revision)
                .ok_or_else(|| failure("VALIDATION_FAILED", "前序操作没有目标任务基线"))?
        }
        None => return Err(failure("VALIDATION_FAILED", "任务更新必须有基线")),
    };
    if base > current {
        return Err(failure("CONFLICT", "任务版本超前"));
    }
    Ok(())
}

fn validated_patch(
    document: &TaskDocument,
    id: Uuid,
    op: &SyncCommand,
) -> Result<TaskPatch, SkerryError> {
    let patch = op
        .patch
        .as_object()
        .ok_or_else(|| failure("VALIDATION_FAILED", "任务字段无效"))?;
    let conditions = op
        .preconditions
        .as_object()
        .ok_or_else(|| failure("VALIDATION_FAILED", "任务前置条件无效"))?;
    const FIELDS: &[&str] = &[
        "title",
        "description",
        "start_date",
        "end_date",
        "importance",
    ];
    if patch.is_empty()
        || patch.len() != conditions.len()
        || patch.iter().any(|(key, v)| {
            !FIELDS.contains(&key.as_str()) || v.is_null() || !conditions.contains_key(key)
        })
    {
        return Err(failure("VALIDATION_FAILED", "任务字段与前置条件不完整"));
    }
    let actual = serde_json::to_value(document.node(id))
        .map_err(|e| SkerryError::Internal(e.to_string()))?;
    for (key, value) in patch {
        let wanted = if key == "title" {
            value
                .as_str()
                .map(|v| json!(v.trim()))
                .unwrap_or_else(|| value.clone())
        } else {
            value.clone()
        };
        if actual.get(key) != conditions.get(key) && actual.get(key) != Some(&wanted) {
            return Err(failure("CONFLICT", format!("任务字段 {key} 已被修改")));
        }
    }
    let fields: TaskPatch = serde_json::from_value(op.patch.clone())
        .map_err(|e| failure("VALIDATION_FAILED", e.to_string()))?;
    Ok(fields)
}

fn save(
    conn: &Connection,
    path: &str,
    old: Option<(&TaskDocument, &str)>,
    document: &TaskDocument,
    task_id: Uuid,
) -> Result<SyncMutation, SkerryError> {
    document.validate().map_err(SkerryError::TaskValidation)?;
    let hash = version_token(path, document.revision);
    let changes = prepare_task_changes(conn, path, old, document, &hash)?;
    replace_document_with_connection(conn, path, &hash, document)?;
    Ok(SyncMutation {
        changes,
        result: json!({"task_id":task_id,"document_version":{"revision":document.revision,"content_hash":hash}}),
    })
}

fn tree_shape(document: &TaskDocument) -> serde_json::Value {
    let mut nodes: Vec<_> = document.tasks.iter().collect();
    nodes.sort_by_key(|n| n.id);
    serde_json::Value::Array(
        nodes
            .into_iter()
            .map(|n| json!([n.id, n.parent_id, n.position, n.status]))
            .collect(),
    )
}

fn apply_action(
    document: &mut TaskDocument,
    op: &SyncCommand,
    id: Uuid,
    version: DocumentVersion,
    now: chrono::DateTime<chrono::Utc>,
    next: i64,
) -> Result<(), SkerryError> {
    let task = document
        .node(id)
        .ok_or_else(|| failure("ENTITY_DELETED", "任务不存在"))?;
    let mismatch = || {
        failure(
            "CONFLICT",
            "任务状态、归档或树结构已变更，请核对本机和电脑版本",
        )
    };
    let fields = op
        .patch
        .as_object()
        .ok_or_else(|| invalid("操作参数错误"))?;
    let allowed: &[&str] = match op.kind.as_str() {
        "task.set_status" => &["status", "cascade", "closure_note"],
        "task.archive" => &["archived"],
        _ => &["new_parent_id", "position"],
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid("任务操作包含未知字段"));
    }
    let mut input = op.patch.clone();
    input["task_id"] = json!(id);
    input["expected_version"] = json!(version);
    let decode = |e: serde_json::Error| invalid(e.to_string());
    let start = document.audit.len();
    match op.kind.as_str() {
        "task.set_status" => {
            let request: TaskStatusRequest = serde_json::from_value(input).map_err(decode)?;
            let mut expected = json!({"status":task.status,"closure_note":task.closure_note});
            if request.cascade {
                if task.role != TaskRole::Root || !request.status.is_terminal() {
                    return Err(invalid("只有根任务完成或取消时可级联"));
                }
                expected["tree"] = tree_shape(document);
            }
            if op.preconditions != expected {
                return Err(mismatch());
            }
            apply_status(document, request, now, next)?;
        }
        "task.archive" => {
            let request: ArchiveTaskRequest = serde_json::from_value(input).map_err(decode)?;
            if op.preconditions != json!({"archived":task.archived_at.is_some()}) {
                return Err(mismatch());
            }
            apply_archive(document, request, now, next)?;
        }
        _ => {
            let request: MoveSubtaskRequest = serde_json::from_value(input).map_err(decode)?;
            if request.position < 0 || document.node(request.new_parent_id).is_none() {
                return Err(invalid("移动位置或父任务无效"));
            }
            if op.preconditions != json!({"tree":tree_shape(document)}) {
                return Err(mismatch());
            }
            apply_move(document, request, now, next)?;
        }
    }
    // A device operation emits at most one audit per affected node.
    let operation = parse_id(&op.operation_id)?;
    for event in &mut document.audit[start..] {
        event.id = if event.task_id == id {
            operation
        } else {
            let hash = Sha256::new()
                .chain_update(operation.as_bytes())
                .chain_update(event.task_id.as_bytes())
                .finalize();
            let mut bytes = [0; 16];
            bytes.copy_from_slice(&hash[..16]);
            Uuid::from_bytes(bytes)
        };
    }
    Ok(())
}
