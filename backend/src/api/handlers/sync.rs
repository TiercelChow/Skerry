//! Read-side protocol only. Never advertises bidirectional commands or assets.
use crate::{
    error::SkerryError,
    infra::{sync_feed::SyncFeedStore, sync_store::SyncStore},
    models::{
        sync::{decode_sync_json, failure, validate_uuid},
        sync_feed::*,
    },
    AppContext,
};
use axum::{
    body::Bytes,
    extract::{rejection::QueryRejection, DefaultBodyLimit, Path, Query, State},
    http::{header, HeaderMap},
    routing::{get, post},
    Json, Router,
};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::sync::Arc;

pub fn router(ctx: Arc<AppContext>) -> Router {
    Router::new()
        .route("/handshake", post(handshake))
        .route("/bootstrap", post(bootstrap))
        .route("/bootstrap/:id/pages", get(page))
        .route("/bootstrap/:id/release", post(release))
        .route("/pull", post(pull))
        .route("/receipts", post(receipts))
        .fallback(unsupported)
        .layer(DefaultBodyLimit::max(64 * 1024))
        .with_state(ctx)
}
fn guard(headers: &HeaderMap) -> Result<(), SkerryError> {
    let denied = || failure("ACCESS_DENIED", "同步不接受跨站浏览器请求");
    if headers
        .get("sec-fetch-site")
        .is_some_and(|v| v == "cross-site")
    {
        return Err(denied());
    }
    if let Some(origin) = headers.get(header::ORIGIN) {
        let origin =
            reqwest::Url::parse(origin.to_str().map_err(|_| denied())?).map_err(|_| denied())?;
        let host = headers
            .get(header::HOST)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(denied)?;
        let authority =
            reqwest::Url::parse(&format!("{}://{host}", origin.scheme())).map_err(|_| denied())?;
        if !matches!(origin.scheme(), "http" | "https")
            || origin.host_str() != authority.host_str()
            || origin.port_or_known_default() != authority.port_or_known_default()
            || origin.path() != "/"
            || origin.query().is_some()
            || origin.fragment().is_some()
            || !origin.username().is_empty()
            || origin.password().is_some()
        {
            return Err(denied());
        }
    }
    Ok(())
}
fn body<T: DeserializeOwned>(bytes: Bytes) -> Result<T, SkerryError> {
    decode_sync_json(&bytes, 64 * 1024)
}
async fn run<T: Send + 'static, F: FnOnce() -> Result<T, SkerryError> + Send + 'static>(
    work: F,
) -> Result<Json<T>, SkerryError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| SkerryError::Internal(format!("同步任务失败: {e}")))?
        .map(Json)
}
async fn handshake(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Json<SyncHandshakeResponse>, SkerryError> {
    guard(&headers)?;
    let request = body::<SyncHandshakeRequest>(bytes)?;
    run(move || {
        let (instance, identity) = super::offline::identity_for_sync(&ctx.db)?;
        SyncFeedStore::new(ctx.db.clone()).handshake(instance, identity, request)
    })
    .await
}
async fn bootstrap(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Json<SyncBootstrapSummary>, SkerryError> {
    guard(&headers)?;
    let session = body::<SyncSession>(bytes)?;
    run(move || SyncFeedStore::new(ctx.db.clone()).bootstrap(session)).await
}
async fn page(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    query: Result<Query<SyncPageQuery>, QueryRejection>,
) -> Result<Json<SyncBootstrapPage>, SkerryError> {
    guard(&headers)?;
    let Query(query) = query.map_err(|e| failure("VALIDATION_FAILED", e.to_string()))?;
    run(move || SyncFeedStore::new(ctx.db.clone()).page(&id, query)).await
}
async fn release(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    bytes: Bytes,
) -> Result<Json<Value>, SkerryError> {
    guard(&headers)?;
    let session = body::<SyncSession>(bytes)?;
    run(move || {
        SyncFeedStore::new(ctx.db.clone())
            .release(&id, session)
            .map(|released| json!({"released":released}))
    })
    .await
}
async fn pull(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Json<SyncPullResponse>, SkerryError> {
    guard(&headers)?;
    let request = body::<SyncPullRequest>(bytes)?;
    run(move || SyncFeedStore::new(ctx.db.clone()).pull(request)).await
}
async fn receipts(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Json<Value>, SkerryError> {
    guard(&headers)?;
    let request = body::<SyncReceiptRequest>(bytes)?;
    if request.operation_ids.len() > 100 {
        return Err(failure("LIMIT_EXCEEDED", "一次最多查询 100 项回执"));
    }
    run(move||{
  let feed=SyncFeedStore::new(ctx.db.clone());feed.verify_session(&SyncSession{identity:request.identity.clone(),device_id:request.device_id.clone()})?;
  let store=SyncStore::new(ctx.db.clone());let mut results=Vec::new();
  for id in request.operation_ids{validate_uuid(&id)?;let receipt=store.receipt(&request.identity,&request.device_id,&id)?;results.push(json!({"operation_id":id,"status":if receipt.is_some(){"accepted"}else{"unknown"},"receipt":receipt}));}
  Ok(json!({"identity":request.identity,"results":results}))
 }).await
}

async fn unsupported() -> SkerryError {
    failure("PROTOCOL_UNSUPPORTED", "此同步能力尚未开放")
}
