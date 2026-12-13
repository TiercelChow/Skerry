//! Task-text read feed. All existing task writers join this journal transaction.
use crate::{
    error::SkerryError,
    infra::{
        sqlite_store::SqliteStore, sync_store::SyncStore,
        task_index_store::load_document_with_connection,
    },
    models::{
        sync::{failure, validate_uuid, SyncEntityChange, SyncIdentity},
        sync_feed::*,
        task::{DocumentVersion, TaskDocument},
    },
};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::Arc};

const CHUNK: usize = 256 * 1024;
const MAX_SNAPSHOT: usize = 32 * 1024 * 1024;
const MAX_RECORDS: usize = 100_000;
const SNAPSHOT_TTL: i64 = 30 * 60;
const CURSOR_TTL: i64 = 90 * 24 * 60 * 60;
pub fn task_kind(kind: &str) -> bool {
    matches!(
        kind,
        "task" | "task_document" | "task_progress" | "task_audit"
    )
}
fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
fn encode<T: serde::Serialize>(value: &T) -> Result<String, SkerryError> {
    serde_json::to_string(value).map_err(|e| SkerryError::Internal(e.to_string()))
}
fn identity(conn: &Connection) -> Result<SyncIdentity, SkerryError> {
    let mut values = Vec::new();
    for key in ["offline_dataset_id", "offline_generation"] {
        conn.execute(
            "INSERT OR IGNORE INTO app_state(key,value) VALUES(?1,?2)",
            params![key, uuid::Uuid::new_v4().to_string()],
        )?;
        values.push(
            conn.query_row("SELECT value FROM app_state WHERE key=?1", [key], |r| {
                r.get::<_, String>(0)
            })?,
        );
    }
    let value = SyncIdentity {
        dataset_id: values.remove(0),
        generation: values.remove(0),
    };
    validate_uuid(&value.dataset_id)?;
    validate_uuid(&value.generation)?;
    Ok(value)
}

fn entities(
    path: &str,
    version: &str,
    doc: &TaskDocument,
) -> Result<BTreeMap<(String, String), SyncEntityChange>, SkerryError> {
    let document_id = hash(path.as_bytes());
    let mut result = BTreeMap::new();
    let mut add = |kind: &str, id: String, payload: Value| {
        result.insert(
            (kind.into(), id.clone()),
            SyncEntityChange {
                kind: kind.into(),
                entity_id: id,
                revision: doc.revision,
                deleted: false,
                payload,
            },
        );
    };
    add(
        "task_document",
        document_id.clone(),
        json!({"document_id":document_id,"document_kind":doc.document_kind,"storage_month":doc.storage_month,"document_version":DocumentVersion{revision:doc.revision,content_hash:version.into()}}),
    );
    for node in &doc.tasks {
        let mut payload =
            serde_json::to_value(node).map_err(|e| SkerryError::Internal(e.to_string()))?;
        payload["document_id"] = json!(document_id);
        add("task", node.id.to_string(), payload);
    }
    for entry in &doc.progress {
        let mut payload =
            serde_json::to_value(entry).map_err(|e| SkerryError::Internal(e.to_string()))?;
        payload["document_id"] = json!(document_id);
        add("task_progress", entry.id.to_string(), payload);
    }
    for entry in &doc.audit {
        let mut payload =
            serde_json::to_value(entry).map_err(|e| SkerryError::Internal(e.to_string()))?;
        payload["document_id"] = json!(document_id);
        add("task_audit", entry.id.to_string(), payload);
    }
    Ok(result)
}

pub(crate) fn prepare_task_changes(
    conn: &Connection,
    path: &str,
    old: Option<(&TaskDocument, &str)>,
    new: &TaskDocument,
    version: &str,
) -> Result<Vec<SyncEntityChange>, SkerryError> {
    let previous = match old {
        Some((doc, hash)) => entities(path, hash, doc)?,
        None => BTreeMap::new(),
    };
    let current = entities(path, version, new)?;
    let mut changes = Vec::new();
    for (key, change) in &current {
        if previous.get(key).map(|old| &old.payload) != Some(&change.payload) {
            changes.push(change.clone());
        }
    }
    for (key, old) in &previous {
        if !current.contains_key(key) {
            let mut deleted = old.clone();
            deleted.deleted = true;
            deleted.payload = Value::Null;
            changes.push(deleted);
        }
    }
    if changes.is_empty() {
        return Ok(Vec::new());
    }
    let identity = identity(conn)?;
    for change in &mut changes {
        let head:Option<(i64,bool)>=conn.query_row("SELECT revision,deleted FROM sync_entity_heads WHERE dataset_id=?1 AND generation=?2 AND kind=?3 AND entity_id=?4",params![identity.dataset_id,identity.generation,change.kind,change.entity_id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
        if head.is_some_and(|(_, deleted)| deleted && !change.deleted) {
            return Err(failure("ENTITY_DELETED", "任务 ID 已被删除，不能隐式复用"));
        }
        let previous_version = head.map(|(revision, _)| revision).or_else(|| {
            previous
                .get(&(change.kind.clone(), change.entity_id.clone()))
                .map(|c| c.revision)
        });
        change.revision = match previous_version {
            Some(v) => v
                .checked_add(1)
                .filter(|v| *v <= 9_007_199_254_740_991)
                .ok_or_else(|| failure("LIMIT_EXCEEDED", "同步版本已达上限"))?,
            None => change.revision,
        };
    }
    Ok(changes)
}

pub fn record_task_document(
    conn: &Connection,
    path: &str,
    old: Option<(&TaskDocument, &str)>,
    new: &TaskDocument,
    version: &str,
) -> Result<(), SkerryError> {
    let changes = prepare_task_changes(conn, path, old, new, version)?;
    if changes.is_empty() {
        return Ok(());
    }
    let identity = identity(conn)?;
    let aggregate_id = hash(path.as_bytes());
    conn.execute("INSERT INTO sync_change_log(dataset_id,generation,transaction_id,device_id,operation_id,aggregate_id,changes_json,created_at) VALUES(?1,?2,?3,'server',?4,?5,?6,?7)",params![identity.dataset_id,identity.generation,uuid::Uuid::new_v4().to_string(),uuid::Uuid::new_v4().to_string(),aggregate_id,encode(&changes)?,chrono::Utc::now().to_rfc3339()])?;
    let seq = conn.last_insert_rowid();
    for c in changes {
        conn.execute("INSERT INTO sync_entity_heads(dataset_id,generation,kind,entity_id,aggregate_id,revision,deleted,server_seq) VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(dataset_id,generation,kind,entity_id) DO UPDATE SET revision=excluded.revision,deleted=excluded.deleted,server_seq=excluded.server_seq,aggregate_id=excluded.aggregate_id",params![identity.dataset_id,identity.generation,c.kind,c.entity_id,aggregate_id,c.revision,c.deleted,seq])?;
    }
    Ok(())
}

pub struct SyncFeedStore {
    db: Arc<SqliteStore>,
}
impl SyncFeedStore {
    pub fn new(db: Arc<SqliteStore>) -> Self {
        Self { db }
    }
    fn session(conn: &Connection, s: &SyncSession) -> Result<(), SkerryError> {
        SyncStore::verify_identity(conn, &s.identity)?;
        validate_uuid(&s.device_id)?;
        let found:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM sync_feed_devices WHERE dataset_id=?1 AND generation=?2 AND device_id=?3)",params![s.identity.dataset_id,s.identity.generation,s.device_id],|r|r.get(0))?;
        if !found {
            return Err(failure("DEVICE_UNKNOWN", "请先握手"));
        }
        Ok(())
    }
    pub fn handshake(
        &self,
        instance: String,
        identity: SyncIdentity,
        request: SyncHandshakeRequest,
    ) -> Result<SyncHandshakeResponse, SkerryError> {
        if request.protocol != 2 || request.client_schema != 2 {
            return Err(failure("PROTOCOL_UNSUPPORTED", "需要同步协议 2"));
        }
        if request.subscriptions.tasks != "text" {
            return Err(failure(
                "SCOPE_UNSUPPORTED",
                "任务变更流需订阅 text，附件另行同步",
            ));
        }
        validate_uuid(&request.device_id)?;
        self.db.transaction(|c|{
   SyncStore::verify_identity(c,&identity)?;
   if request.known_identity.as_ref().is_some_and(|known|known!=&identity){return Err(failure("IDENTITY_MISMATCH","已连接数据集发生变化"));}
   let count:i64=c.query_row("SELECT COUNT(*) FROM sync_feed_devices WHERE dataset_id=?1 AND generation=?2",params![identity.dataset_id,identity.generation],|r|r.get(0))?;
   let exists:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM sync_feed_devices WHERE dataset_id=?1 AND generation=?2 AND device_id=?3)",params![identity.dataset_id,identity.generation,request.device_id],|r|r.get(0))?;
   if !exists&&count>=32{return Err(failure("LIMIT_EXCEEDED","同步设备数达到当前上限"));}
   c.execute("INSERT INTO sync_feed_devices(dataset_id,generation,device_id,seen_at) VALUES(?1,?2,?3,?4) ON CONFLICT(dataset_id,generation,device_id) DO UPDATE SET seen_at=excluded.seen_at",params![identity.dataset_id,identity.generation,request.device_id,chrono::Utc::now().timestamp()])?;
   Ok(SyncHandshakeResponse{protocol:2,instance_id:instance,identity,scope_version:TASK_TEXT_SCOPE.into(),capabilities:vec!["tasks_text_feed".into(),"frozen_bootstrap".into(),"operation_receipts".into(),"task_field_updates".into(),"task_creations".into(),"task_actions".into(),"task_files".into(),"memo_sync".into(),"reader_sync".into(),"shelf_sync".into(),"task_chunks".into(),"failure_receipts".into()],max_page_bytes:CHUNK})
  })
    }
    fn cursor(conn: &Connection, s: &SyncSession, seq: i64) -> Result<String, SkerryError> {
        let now = chrono::Utc::now().timestamp();
        let existing:Option<String>=conn.query_row("SELECT token FROM sync_feed_cursors WHERE dataset_id=?1 AND generation=?2 AND device_id=?3 AND scope=?4 AND seq=?5 AND expires_at>?6 LIMIT 1",params![s.identity.dataset_id,s.identity.generation,s.device_id,TASK_TEXT_SCOPE,seq,now],|r|r.get(0)).optional()?;
        if let Some(token) = existing {
            return Ok(token);
        }
        // Retain a bounded token history. Active frozen baselines keep their cursor.
        conn.execute("DELETE FROM sync_feed_cursors WHERE expires_at<=?1 AND token NOT IN (SELECT cursor FROM sync_feed_snapshots WHERE expires_at>?1)", [now])?;
        conn.execute("DELETE FROM sync_feed_cursors WHERE token IN (SELECT token FROM sync_feed_cursors WHERE dataset_id=?1 AND generation=?2 AND device_id=?3 AND scope=?4 AND token NOT IN (SELECT cursor FROM sync_feed_snapshots WHERE expires_at>?5) ORDER BY seq DESC LIMIT -1 OFFSET 1023)", params![s.identity.dataset_id,s.identity.generation,s.device_id,TASK_TEXT_SCOPE,now])?;
        let token = uuid::Uuid::new_v4().to_string();
        conn.execute("INSERT INTO sync_feed_cursors(token,dataset_id,generation,device_id,scope,seq,expires_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![token,s.identity.dataset_id,s.identity.generation,s.device_id,TASK_TEXT_SCOPE,seq,now+CURSOR_TTL])?;
        Ok(token)
    }
    fn position(conn: &Connection, s: &SyncSession, token: &str) -> Result<i64, SkerryError> {
        validate_uuid(token)?;
        let row:Option<(i64,i64)>=conn.query_row("SELECT seq,expires_at FROM sync_feed_cursors WHERE token=?1 AND dataset_id=?2 AND generation=?3 AND device_id=?4 AND scope=?5",params![token,s.identity.dataset_id,s.identity.generation,s.device_id,TASK_TEXT_SCOPE],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
        match row {
            Some((seq, expires)) if expires > chrono::Utc::now().timestamp() => Ok(seq),
            Some(_) => Err(failure("CURSOR_EXPIRED", "请重新准备基线，保留本机编辑")),
            None => Err(failure("CURSOR_INVALID", "游标不属于当前设备或范围")),
        }
    }
    pub fn bootstrap(&self, s: SyncSession) -> Result<SyncBootstrapSummary, SkerryError> {
        self.db.transaction(|conn|{
  Self::session(conn,&s)?;let now=chrono::Utc::now().timestamp();
  conn.execute("DELETE FROM sync_feed_snapshots WHERE expires_at<=?1",[now])?;
  let active:i64=conn.query_row("SELECT COUNT(*) FROM sync_feed_snapshots",[],|r|r.get(0))?;
  if active>=4{return Err(failure("LIMIT_EXCEEDED","初始同步任务已满，稍后重试"));}
  let records:i64=conn.query_row("SELECT (SELECT COUNT(*) FROM task_documents)+(SELECT COUNT(*) FROM task_nodes)+(SELECT COUNT(*) FROM task_progress)+(SELECT COUNT(*) FROM task_audit_events)",[],|r|r.get(0))?;
  let raw_bytes:i64=conn.query_row("SELECT (SELECT COALESCE(SUM(length(CAST(title AS BLOB))+length(CAST(description AS BLOB))+COALESCE(length(CAST(closure_note AS BLOB)),0)),0) FROM task_nodes)+(SELECT COALESCE(SUM(length(CAST(note AS BLOB))),0) FROM task_progress)+(SELECT COALESCE(SUM(length(CAST(note AS BLOB))),0) FROM task_audit_events)",[],|r|r.get(0))?;
  if records>MAX_RECORDS as i64 || raw_bytes>MAX_SNAPSHOT as i64{return Err(failure("LIMIT_EXCEEDED","任务文本基线超过当前 100000 条或 32 MiB 上限"));}
  let paths:Vec<(String,String)>={let mut q=conn.prepare("SELECT path,content_hash FROM task_documents ORDER BY path")?;let rows=q.query_map([],|r|Ok((r.get(0)?,r.get(1)?)))?;rows.collect::<Result<_,_>>()?};
  let mut all=Vec::new();let mut encoded_bytes=16usize;
  for (path,hash) in paths {
   let doc=load_document_with_connection(conn,&path)?.ok_or_else(||SkerryError::Internal("任务文档消失".into()))?;
   for (_,mut entity) in entities(&path,&hash,&doc)?{
    let revision:Option<i64>=conn.query_row("SELECT revision FROM sync_entity_heads WHERE dataset_id=?1 AND generation=?2 AND kind=?3 AND entity_id=?4",params![s.identity.dataset_id,s.identity.generation,entity.kind,entity.entity_id],|r|r.get(0)).optional()?;
    entity.revision=revision.unwrap_or(entity.revision);
    encoded_bytes+=encode(&entity)?.len()+1;
    if encoded_bytes>MAX_SNAPSHOT || all.len()>=MAX_RECORDS{return Err(failure("LIMIT_EXCEEDED","任务文本基线超过当前 100000 条或 32 MiB 上限"));}
    all.push(entity);
   }
  }
  let watermark:i64=conn.query_row("SELECT COALESCE(MAX(seq),0) FROM sync_change_log WHERE dataset_id=?1 AND generation=?2",params![s.identity.dataset_id,s.identity.generation],|r|r.get(0))?;
  let count=all.len();let text=encode(&json!({"entities":all}))?;
  if text.len()>MAX_SNAPSHOT{return Err(failure("LIMIT_EXCEEDED","任务文本基线超过当前 32 MiB 上限"));}
  let pages=split(&text);let id=uuid::Uuid::new_v4().to_string();let digest=hash(text.as_bytes());let cursor=Self::cursor(conn,&s,watermark)?;
  conn.execute("INSERT INTO sync_feed_snapshots(id,dataset_id,generation,device_id,cursor,record_count,chunk_count,byte_count,sha256,expires_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![id,s.identity.dataset_id,s.identity.generation,s.device_id,cursor,count,pages.len(),text.len(),digest,now+SNAPSHOT_TTL])?;
  for (index,fragment) in pages.iter().enumerate(){conn.execute("INSERT INTO sync_feed_snapshot_pages(snapshot_id,page_index,fragment,sha256) VALUES(?1,?2,?3,?4)",params![id,index,fragment,hash(fragment.as_bytes())])?;}
  Ok(SyncBootstrapSummary{identity:s.identity,scope_version:TASK_TEXT_SCOPE.into(),bootstrap_id:id,cursor,record_count:count,chunk_count:pages.len(),byte_count:text.len(),snapshot_sha256:digest})
 })
    }
    pub fn page(&self, id: &str, query: SyncPageQuery) -> Result<SyncBootstrapPage, SkerryError> {
        validate_uuid(id)?;
        let session = SyncSession {
            identity: SyncIdentity {
                dataset_id: query.dataset_id,
                generation: query.generation,
            },
            device_id: query.device_id,
        };
        self.db.with_connection(|conn|{
   Self::session(conn,&session)?;
   let row:Option<(String,usize,String,i64)>=conn.query_row("SELECT cursor,chunk_count,sha256,expires_at FROM sync_feed_snapshots WHERE id=?1 AND dataset_id=?2 AND generation=?3 AND device_id=?4",params![id,session.identity.dataset_id,session.identity.generation,session.device_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
   let (cursor,count,digest,expires)=row.ok_or_else(||failure("SNAPSHOT_EXPIRED","基线不存在或不属于当前设备"))?;
   if expires<=chrono::Utc::now().timestamp(){return Err(failure("SNAPSHOT_EXPIRED","初始基线已过期"));}
   if query.page>=count{return Err(failure("VALIDATION_FAILED","基线页码越界"));}
   let (fragment,fragment_sha256)=conn.query_row("SELECT fragment,sha256 FROM sync_feed_snapshot_pages WHERE snapshot_id=?1 AND page_index=?2",params![id,query.page],|r|Ok((r.get(0)?,r.get(1)?)))?;
   Ok(SyncBootstrapPage{identity:session.identity,scope_version:TASK_TEXT_SCOPE.into(),bootstrap_id:id.into(),cursor,page_index:query.page,chunk_count:count,next_page:if query.page+1<count{Some(query.page+1)}else{None},fragment,fragment_sha256,snapshot_sha256:digest})
  })
    }
    pub fn verify_session(&self, session: &SyncSession) -> Result<(), SkerryError> {
        self.db.with_connection(|c| Self::session(c, session))
    }
    pub fn release(&self, id: &str, session: SyncSession) -> Result<bool, SkerryError> {
        validate_uuid(id)?;
        self.db.transaction(|c|{Self::session(c,&session)?;Ok(c.execute("DELETE FROM sync_feed_snapshots WHERE id=?1 AND dataset_id=?2 AND generation=?3 AND device_id=?4",params![id,session.identity.dataset_id,session.identity.generation,session.device_id])?>0)})
    }
    pub fn pull(&self, request: SyncPullRequest) -> Result<SyncPullResponse, SkerryError> {
        if request.limit == 0 || request.limit > 100 {
            return Err(failure("VALIDATION_FAILED", "增量页大小必须为 1–100"));
        }
        let s = SyncSession {
            identity: request.identity,
            device_id: request.device_id,
        };
        self.db.transaction(|conn| {
            Self::session(conn, &s)?;
            let after = Self::position(conn, &s, &request.cursor)?;
            if let Some(ack) = request.ack_cursor {
                let position = Self::position(conn, &s, &ack)?;
                if position > after { return Err(failure("CURSOR_INVALID", "确认游标不能超前")); }
                conn.execute("UPDATE sync_feed_devices SET acked_seq=MAX(acked_seq,?1) WHERE dataset_id=?2 AND generation=?3 AND device_id=?4", params![position,s.identity.dataset_id,s.identity.generation,s.device_id])?;
            }
            // Read bounded metadata first. Do not materialize 100 potentially huge
            // transaction bodies before enforcing the response size limit.
            let rows: Vec<(i64,String,String,String,usize)> = {
                let mut q=conn.prepare("SELECT seq,transaction_id,operation_id,aggregate_id,length(CAST(changes_json AS BLOB)) FROM sync_change_log WHERE dataset_id=?1 AND generation=?2 AND seq>?3 ORDER BY seq LIMIT ?4")?;
                let rows=q.query_map(params![s.identity.dataset_id,s.identity.generation,after,request.limit],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
                rows.collect::<Result<_,_>>()?
            };
            let mut transactions=Vec::new();
            let mut scanned=after;
            let mut bytes=0;
            for (seq,transaction_id,operation_id,aggregate_id,raw_size) in rows {
                if raw_size>1024*1024 {
                    let relevant:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM sync_change_log,json_each(changes_json) WHERE seq=?1 AND json_extract(json_each.value,'$.kind') IN ('task','task_document','task_progress','task_audit'))",[seq],|r|r.get(0))?;
                    if relevant { return Err(failure("REBASE_REQUIRED", "此变更较大，请用分片基线更新")); }
                    scanned=seq;
                    continue;
                }
                let text:String=conn.query_row("SELECT changes_json FROM sync_change_log WHERE seq=?1",[seq],|r|r.get(0))?;
                let changes:Vec<SyncEntityChange>=serde_json::from_str(&text).map_err(|e|SkerryError::Internal(e.to_string()))?;
                let changes:Vec<_>=changes.into_iter().filter(|c|task_kind(&c.kind)).collect();
                if !changes.is_empty() {
                    let size=encode(&changes)?.len();
                    if bytes+size>1024*1024 { break; }
                    bytes+=size;
                    transactions.push(SyncFeedTransaction{server_seq:seq.to_string(),transaction_id,operation_id,aggregate_id,changes});
                }
                scanned=seq;
            }
            let has_more:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM sync_change_log WHERE dataset_id=?1 AND generation=?2 AND seq>?3)",params![s.identity.dataset_id,s.identity.generation,scanned],|r|r.get(0))?;
            let next_cursor=Self::cursor(conn,&s,scanned)?;
            Ok(SyncPullResponse{identity:s.identity,scope_version:TASK_TEXT_SCOPE.into(),transactions,next_cursor,has_more})
        })
    }
}

fn split(text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let mut end = (start + CHUNK).min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        result.push(&text[start..end]);
        start = end;
    }
    result
}
