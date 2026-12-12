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
