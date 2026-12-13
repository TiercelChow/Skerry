use super::super::task_attachment::{self, AttachmentScope};
use super::{
    guard, run, validate_uuid, AppContext, HeaderMap, Json, Path, Query, SkerryError, State,
    SyncFeedStore, SyncSession,
};
use crate::{
    infra::task_attachments::{FilePage, TaskAttachmentStore},
    models::sync::{failure, SyncIdentity},
};
use axum::{extract::Multipart, http::StatusCode, response::Response};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FileQuery {
    dataset_id: String,
    generation: String,
    device_id: String,
    task_id: Option<String>,
    progress_id: Option<String>,
    sha256: Option<String>,
    after: Option<String>,
    offset: Option<u64>,
    size: Option<u64>,
    filename: Option<String>,
}
impl FileQuery {
    fn check(&self, ctx: &AppContext, headers: &HeaderMap) -> Result<(), SkerryError> {
        guard(headers)?;
        SyncFeedStore::new(ctx.db.clone()).verify_session(&SyncSession {
            identity: SyncIdentity {
                dataset_id: self.dataset_id.clone(),
                generation: self.generation.clone(),
            },
            device_id: self.device_id.clone(),
        })
    }
    fn target(&self, id: &str) -> Result<(&str, &str), SkerryError> {
        validate_uuid(id)?;
        let task = self.task_id.as_deref().unwrap_or_default();
        validate_uuid(task)?;
        if let Some(progress) = &self.progress_id {
            validate_uuid(progress)?;
        }
        let hash = self.sha256.as_deref().unwrap_or_default();
        if self.after.is_some()
            || hash.len() != 64
            || !hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(failure("VALIDATION_FAILED", "请提供 SHA-256 摘要"));
        }
        Ok((task, hash))
    }
}
pub(super) async fn list(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    Query(query): Query<FileQuery>,
) -> Result<Json<FilePage>, SkerryError> {
    query.check(&ctx, &headers)?;
    if query.task_id.is_some() || query.progress_id.is_some() || query.sha256.is_some() {
        return Err(failure("VALIDATION_FAILED", "清单仅支持 after 游标"));
    }
    if let Some(after) = &query.after {
        validate_uuid(after)?;
    }
    run(move || {
        TaskAttachmentStore::new(ctx.db.clone())
            .manifest(query.after.as_deref().unwrap_or_default())
    })
    .await
}
pub(super) async fn upload(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<FileQuery>,
    multipart: Multipart,
) -> Result<Response, SkerryError> {
    query.check(&ctx, &headers)?;
    let (task, hash) = query.target(&id)?;
    let scope = AttachmentScope {
        progress_id: query.progress_id.clone(),
        upload_key: None,
    };
    Ok(
        task_attachment::upload_inner(ctx, task.into(), scope, multipart, Some((id, hash.into())))
            .await,
    )
}
pub(super) async fn download(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<FileQuery>,
) -> Result<Response, SkerryError> {
    query.check(&ctx, &headers)?;
    let (task, hash) = query.target(&id)?;
    TaskAttachmentStore::new(ctx.db.clone()).verify_file(
        &id,
        task,
        query.progress_id.as_deref(),
        hash,
        false,
    )?;
    Ok(task_attachment::download(State(ctx), Path(id)).await)
}
pub(super) async fn remove(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<FileQuery>,
) -> Result<StatusCode, SkerryError> {
    query.check(&ctx, &headers)?;
    let (task, hash) = query.target(&id)?;
    TaskAttachmentStore::new(ctx.db.clone()).verify_file(
        &id,
        task,
        query.progress_id.as_deref(),
        hash,
        true,
    )?;
    Ok(StatusCode::NO_CONTENT)
}

const PART: u64 = 512 * 1024;
pub(super) async fn read_chunk(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<FileQuery>,
) -> Result<Response, SkerryError> {
    use axum::response::IntoResponse;
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    query.check(&ctx, &headers)?;
    let (task, hash) = query.target(&id)?;
    let store = TaskAttachmentStore::new(ctx.db.clone());
    store.verify_file(&id, task, query.progress_id.as_deref(), hash, false)?;
    let size = store.get(&id)?.size_bytes;
    let offset = query.offset.unwrap_or(0);
    if offset >= size {
        return Err(failure("VALIDATION_FAILED", "无效的附件偏移量"));
    }
    let mut file = tokio::fs::File::open(store.file_path(&id)?).await?;
    file.seek(std::io::SeekFrom::Start(offset)).await?;
    let mut buffer = vec![0; PART.min(size - offset) as usize];
    file.read_exact(&mut buffer).await?;
    Ok((
        StatusCode::PARTIAL_CONTENT,
        [(
            "content-range",
            format!(
                "bytes {}-{}/{}",
                offset,
                offset + buffer.len() as u64 - 1,
                size
            ),
        )],
        buffer,
    )
        .into_response())
}

pub(super) async fn append_chunk(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<FileQuery>,
    body: axum::body::Bytes,
) -> Result<Json<serde_json::Value>, SkerryError> {
    query.check(&ctx, &headers)?;
    run(move || {
        use crate::infra::task_attachments::MAX_ATTACHMENT_BYTES;
        use serde_json::json;
        use sha2::{Digest, Sha256};
        use std::{fs, io::Write};
        let (task, hash) = query.target(&id)?;
        let progress = query.progress_id.as_deref();
        let size = query.size.unwrap_or(0);
        let name = query.filename.as_deref().unwrap_or_default();
        if !(1..=MAX_ATTACHMENT_BYTES).contains(&size)
            || name.trim().is_empty()
            || name.len() > 512
            || name.contains(['/', '\\'])
            || name.chars().any(char::is_control)
            || matches!(name, "." | "..")
        {
            return Err(failure("VALIDATION_FAILED", "无效的附件名称或大小"));
        }
        // Serialize the quota scan, append and final publication. Never hold this across a network await.
        static WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _lock = WRITER
            .lock()
            .map_err(|_| failure("INTERNAL_ERROR", "分片目录不可用"))?;
        query.check(&ctx, &headers)?;
        let store = TaskAttachmentStore::new(ctx.db.clone());
        store.check_owner(task, progress)?;
        if let Ok(item) = store.get(&id) {
            store.verify_file(&id, task, progress, hash, false)?;
            if item.filename != name || item.size_bytes != size {
                return Err(failure("CONFLICT", "附件信息不一致"));
            }
            return Ok(json!({"offset":size,"item":item}));
        }
        let dir = store.directory().join(".sync-parts");
        fs::create_dir_all(&dir)?;
        let key = json!([
            query.dataset_id,
            query.generation,
            query.device_id,
            task,
            progress,
            id,
            hash,
            name,
            size
        ]);
        let path = dir.join(hex::encode(Sha256::digest(key.to_string())));
        let mut used = 0;
        for entry in fs::read_dir(&dir)? {
            let file = entry?;
            if !file.file_type()?.is_file() {
                continue;
            }
            let meta = file.metadata()?;
            if meta
                .modified()?
                .elapsed()
                .is_ok_and(|v| v.as_secs() > 7 * 86400)
            {
                fs::remove_file(file.path())?;
            } else {
                used += meta.len();
            }
        }
        let mut pos = match fs::metadata(&path) {
            Ok(m) => m.len(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
            Err(e) => return Err(e.into()),
        };
        if !body.is_empty() && Some(pos) == query.offset {
            if body.len() as u64 > PART
                || pos + body.len() as u64 > size
                || used + body.len() as u64 > 256 * 1024 * 1024
            {
                return Err(failure("LIMIT_EXCEEDED", "分片超出长度或暂存配额"));
            }
            let mut staged = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)?;
            staged.write_all(&body)?;
            staged.sync_all()?;
            pos += body.len() as u64;
        }
        if pos != size {
            return Ok(json!({"offset":pos,"item":null}));
        }
        let mut digest = Sha256::new();
        std::io::copy(&mut fs::File::open(&path)?, &mut digest)?;
        if hex::encode(digest.finalize()) != hash {
            fs::remove_file(path)?;
            return Err(failure("VALIDATION_FAILED", "附件校验失败，请重新上传"));
        }
        let (mut item, fresh) = store.reserve_with_id(task, progress, name, &id, hash)?;
        if fresh {
            let publish = (|| -> Result<(), SkerryError> {
                fs::rename(&path, store.file_path(&id)?)?;
                store.finish_verified(&id, size, Some(hash))?;
                Ok(())
            })();
            if let Err(e) = publish {
                let _ = store.delete(&id);
                return Err(e);
            }
            item.size_bytes = size;
        }
        Ok(json!({"offset":size,"item":item}))
    })
    .await
}
