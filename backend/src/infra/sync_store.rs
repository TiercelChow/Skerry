//! Explicit business changes, receipt and effects share SqliteStore's transaction.
//! Domain adapters must use the supplied connection, never start a nested commit.
use crate::{
    error::SkerryError,
    infra::sqlite_store::SqliteStore,
    models::sync::{
        failure, validate_uuid, SyncBase, SyncCommand, SyncEntityChange, SyncIdentity, SyncReceipt,
    },
};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::{collections::HashSet, sync::Arc};

const READ_RECEIPT_SQL: &str = "SELECT request_hash,receipt_json FROM sync_operation_receipts WHERE dataset_id=?1 AND generation=?2 AND device_id=?3 AND operation_id=?4";
const READ_RECEIPT_AGGREGATE_SQL: &str = "SELECT aggregate_id FROM sync_operation_receipts WHERE dataset_id=?1 AND generation=?2 AND device_id=?3 AND operation_id=?4";
const READ_ENTITY_HEAD_SQL: &str = "SELECT revision,deleted FROM sync_entity_heads WHERE dataset_id=?1 AND generation=?2 AND kind=?3 AND entity_id=?4";
const INSERT_CHANGE_SQL: &str = "INSERT INTO sync_change_log(dataset_id,generation,transaction_id,device_id,operation_id,aggregate_id,changes_json,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)";
const UPSERT_ENTITY_HEAD_SQL: &str = "INSERT INTO sync_entity_heads(dataset_id,generation,kind,entity_id,aggregate_id,revision,deleted,server_seq) VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(dataset_id,generation,kind,entity_id) DO UPDATE SET aggregate_id=excluded.aggregate_id,revision=excluded.revision,deleted=excluded.deleted,server_seq=excluded.server_seq";
const INSERT_RECEIPT_SQL: &str = "INSERT INTO sync_operation_receipts(dataset_id,generation,device_id,operation_id,request_hash,receipt_json,created_at,aggregate_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)";

pub struct SyncStore {
    db: Arc<SqliteStore>,
}
pub struct SyncMutation {
    pub changes: Vec<SyncEntityChange>,
    pub result: Value,
}

impl SyncStore {
    pub fn new(db: Arc<SqliteStore>) -> Self {
        Self { db }
    }
    pub(crate) fn verify_identity(
        conn: &Connection,
        identity: &SyncIdentity,
    ) -> Result<(), SkerryError> {
        validate_uuid(&identity.dataset_id)?;
        validate_uuid(&identity.generation)?;
        for (key, wanted) in [
            ("offline_dataset_id", &identity.dataset_id),
            ("offline_generation", &identity.generation),
        ] {
            let actual: Option<String> = conn
                .query_row("SELECT value FROM app_state WHERE key=?1", [key], |r| {
                    r.get(0)
                })
                .optional()?;
            if actual.as_ref() != Some(wanted) {
                return Err(failure(
                    "IDENTITY_MISMATCH",
                    "数据集已切换或恢复，保留待同步操作",
                ));
            }
        }
        Ok(())
    }
    pub(crate) fn read_receipt(
        conn: &Connection,
        identity: &SyncIdentity,
        device: &str,
        id: &str,
    ) -> Result<Option<(String, SyncReceipt)>, SkerryError> {
        let row: Option<(String, String)> = conn
            .query_row(
                READ_RECEIPT_SQL,
                params![identity.dataset_id, identity.generation, device, id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        row.map(|(hash, text)| {
            serde_json::from_str(&text)
                .map(|receipt| (hash, receipt))
                .map_err(|e| SkerryError::Internal(format!("同步收据损坏: {e}")))
        })
        .transpose()
    }
    pub fn receipt(
        &self,
        identity: &SyncIdentity,
        device: &str,
        id: &str,
    ) -> Result<Option<SyncReceipt>, SkerryError> {
        validate_uuid(device)?;
        validate_uuid(id)?;
        self.db.with_connection(|c| {
            Self::verify_identity(c, identity)?;
            Ok(Self::read_receipt(c, identity, device, id)?.map(|(_, r)| r))
        })
    }
    pub(crate) fn rejected(
        &self,
        identity: &SyncIdentity,
        device: &str,
        id: &str,
        hash: Option<&str>,
        result: Option<&crate::models::sync_write::SyncPushResult>,
    ) -> Result<Option<crate::models::sync_write::SyncPushResult>, SkerryError> {
        use crate::models::sync_write::SyncPushResult;
        self.db.with_connection(|conn| {
            Self::verify_identity(conn, identity)?;
            if let (Some(digest), Some(outcome)) = (hash, result) {
                conn.execute(
                    "INSERT OR IGNORE INTO sync_rejections
                     (dataset_id,generation,device_id,operation_id,request_hash,status,code,message)
                     SELECT ?1,?2,?3,?4,?5,?6,?7,?8 WHERE NOT EXISTS(
                         SELECT 1 FROM sync_operation_receipts
                         WHERE dataset_id=?1 AND generation=?2 AND device_id=?3 AND operation_id=?4
                     )",
                    params![
                        identity.dataset_id,
                        identity.generation,
                        device,
                        id,
                        digest,
                        outcome.status,
                        outcome.error_code,
                        outcome.message
                    ],
                )?;
            }
            let record = conn
                .query_row(
                    "SELECT request_hash,status,code,message FROM sync_rejections
                 WHERE dataset_id=?1 AND generation=?2 AND device_id=?3 AND operation_id=?4",
                    params![identity.dataset_id, identity.generation, device, id],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            SyncPushResult {
                                operation_id: id.into(),
                                status: row.get(1)?,
                                receipt: None,
                                error_code: row.get(2)?,
                                message: row.get(3)?,
                            },
                        ))
                    },
                )
                .optional()?;
            Ok(record.map(|(old, outcome)| {
                if hash.is_some_and(|value| value != old) {
                    SyncPushResult {
                        operation_id: id.into(),
                        status: "rejected".into(),
                        receipt: None,
                        error_code: Some("OPERATION_ID_REUSED".into()),
                        message: Some("同一操作编号的请求发生变化".into()),
                    }
                } else {
                    outcome
                }
            }))
        })
    }

    pub fn apply<F>(
        &self,
        identity: &SyncIdentity,
        device: &str,
        op: &SyncCommand,
        mutate: F,
    ) -> Result<SyncReceipt, SkerryError>
    where
        F: FnOnce(&Connection) -> Result<SyncMutation, SkerryError>,
    {
        validate_uuid(device)?;
        let hash = op.request_hash()?;
        self.db.transaction(|conn| {
            Self::verify_identity(conn, identity)?;
            if let Some((old, receipt)) =
                Self::read_receipt(conn, identity, device, &op.operation_id)?
            {
                if old != hash {
                    return Err(failure("OPERATION_ID_REUSED", "同一操作编号的请求发生变化"));
                }
                return Ok(receipt);
            }
            for dependency in &op.depends_on {
                if Self::read_receipt(conn, identity, device, dependency)?.is_none() {
                    return Err(failure("DEPENDENCY_PENDING", "前置操作尚未确认"));
                }
            }
            if let Some(SyncBase::Operation { operation_id }) = &op.base {
                let aggregate: String = conn.query_row(
                    READ_RECEIPT_AGGREGATE_SQL,
                    params![
                        identity.dataset_id,
                        identity.generation,
                        device,
                        operation_id
                    ],
                    |r| r.get(0),
                )?;
                if aggregate != op.aggregate_id {
                    return Err(failure("VALIDATION_FAILED", "基线操作不属于此聚合"));
                }
            }
            let mutation = mutate(conn)?;
            let mut seen = HashSet::new();
            if mutation.changes.is_empty() || mutation.changes.len() > 100_000 {
                return Err(failure(
                    "VALIDATION_FAILED",
                    "业务提交必须包含完整、非空的变更",
                ));
            }
            for change in &mutation.changes {
                if change.kind.is_empty()
                    || change.entity_id.is_empty()
                    || change.revision < 1
                    || change.revision > 9_007_199_254_740_991
                    || !seen.insert((&change.kind, &change.entity_id))
                    || change.deleted != change.payload.is_null()
                    || (!change.deleted && !change.payload.is_object())
                {
                    return Err(failure("VALIDATION_FAILED", "变更版本、删除状态或实体重复"));
                }
                let previous: Option<(i64, bool)> = conn
                    .query_row(
                        READ_ENTITY_HEAD_SQL,
                        params![
                            identity.dataset_id,
                            identity.generation,
                            change.kind,
                            change.entity_id
                        ],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                if let Some((revision, deleted)) = previous {
                    if deleted && !change.deleted {
                        return Err(failure("ENTITY_DELETED", "旧操作不能复活已删除内容"));
                    }
                    if revision >= change.revision {
                        return Err(failure("CONFLICT", "服务器版本未递增"));
                    }
                }
            }
            let server_revision = mutation
                .changes
                .iter()
                .find(|change| change.entity_id == op.entity_id)
                .map(|change| change.revision)
                .ok_or_else(|| failure("VALIDATION_FAILED", "变更缺少目标实体"))?;
            let transaction_id = uuid::Uuid::new_v4().to_string();
            let now = chrono::Utc::now().to_rfc3339();
            let changes_json = serde_json::to_string(&mutation.changes)
                .map_err(|e| SkerryError::Internal(e.to_string()))?;
            conn.execute(
                INSERT_CHANGE_SQL,
                params![
                    identity.dataset_id,
                    identity.generation,
                    transaction_id,
                    device,
                    op.operation_id,
                    op.aggregate_id,
                    changes_json,
                    now
                ],
            )?;
            let seq = conn.last_insert_rowid();
            for change in &mutation.changes {
                conn.execute(
                    UPSERT_ENTITY_HEAD_SQL,
                    params![
                        identity.dataset_id,
                        identity.generation,
                        change.kind,
                        change.entity_id,
                        op.aggregate_id,
                        change.revision,
                        change.deleted,
                        seq
                    ],
                )?;
            }
            let receipt = SyncReceipt {
                operation_id: op.operation_id.clone(),
                status: "accepted".into(),
                server_revision,
                server_seq: seq.to_string(),
                transaction_id,
                canonical_changes: mutation.changes,
                result: mutation.result,
            };
            let json = serde_json::to_string(&receipt)
                .map_err(|e| SkerryError::Internal(e.to_string()))?;
            conn.execute(
                INSERT_RECEIPT_SQL,
                params![
                    identity.dataset_id,
                    identity.generation,
                    device,
                    op.operation_id,
                    hash,
                    json,
                    now,
                    op.aggregate_id
                ],
            )?;
            Ok(receipt)
        })
    }
}

#[cfg(test)]
#[path = "sync_store_tests.rs"]
mod tests;
