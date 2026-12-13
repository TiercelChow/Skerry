//! Device-bound local-first sync.
#[path = "sync_files.rs"]
mod files;
#[path = "sync_memos.rs"]
mod memos;
#[path = "sync_reader.rs"]
mod reader;
use crate::{
    error::SkerryError,
    infra::{sync_feed::SyncFeedStore, sync_store::SyncStore},
    models::sync_write::*,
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
        .route("/memos", post(memos::pull))
        .route("/reader", post(reader::pull))
        .route("/shelf", post(reader::pull_shelf))
        .route("/memo-images", get(memos::download))
        .route(
            "/memo-images/:id",
            post(memos::upload).layer(DefaultBodyLimit::max(21 * 1024 * 1024)),
        )
        .route(
            "/memo-images/:id/encoded",
            post(memos::encoded).layer(DefaultBodyLimit::max(28 * 1024 * 1024)),
        )
        .route("/handshake", post(handshake))
        .route("/task-files", get(files::list))
        .route(
            "/task-files/:id/chunks",
            get(files::read_chunk)
                .post(files::append_chunk)
                .layer(DefaultBodyLimit::max(512 * 1024)),
        )
        .route(
            "/task-files/:id",
            get(files::download)
                .delete(files::remove)
                .post(files::upload)
                .layer(DefaultBodyLimit::max(51 * 1024 * 1024)),
        )
        .route("/bootstrap", post(bootstrap))
        .route("/bootstrap/:id/pages", get(page))
        .route("/bootstrap/:id/release", post(release))
        .route("/pull", post(pull))
        .route("/receipts", post(receipts))
        .route(
            "/push",
            post(push).layer(DefaultBodyLimit::max(1024 * 1024)),
        )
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
    run(move || {
        let feed = SyncFeedStore::new(ctx.db.clone());
        feed.verify_session(&SyncSession {
            identity: request.identity.clone(),
            device_id: request.device_id.clone(),
        })?;
        let store = SyncStore::new(ctx.db.clone());
        let mut results = Vec::new();
        for id in request.operation_ids {
            validate_uuid(&id)?;
            if request.include_failures {
                if let Some(outcome) =
                    store.rejected(&request.identity, &request.device_id, &id, None, None)?
                {
                    results.push(json!(outcome));
                    continue;
                }
            }
            let receipt = store.receipt(&request.identity, &request.device_id, &id)?;
            results.push(json!({
                "operation_id": id,
                "status": if receipt.is_some() { "accepted" } else { "unknown" },
                "receipt": receipt
            }));
        }
        Ok(json!({"identity": request.identity, "results": results}))
    })
    .await
}

async fn unsupported() -> SkerryError {
    failure("PROTOCOL_UNSUPPORTED", "此同步能力尚未开放")
}

async fn push(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Json<SyncPushResponse>, SkerryError> {
    guard(&headers)?;
    // Validate every envelope before applying any operation; preserve the strict base requirement.
    let raw: Value = decode_sync_json(&bytes, 1024 * 1024)?;
    if let Some(operations) = raw.get("operations").and_then(Value::as_array) {
        for operation in operations {
            crate::models::sync::SyncCommand::decode(&operation.to_string())?;
        }
    }
    let request: SyncPushRequest =
        serde_json::from_value(raw).map_err(|e| failure("VALIDATION_FAILED", e.to_string()))?;
    if request.protocol != 2 {
        return Err(failure("PROTOCOL_UNSUPPORTED", "需要协议 2"));
    }
    if request.operations.is_empty() || request.operations.len() > 20 {
        return Err(failure("VALIDATION_FAILED", "每批需要 1–20 个操作"));
    }
    let db = ctx.db.clone();
    let session = SyncSession {
        identity: request.identity.clone(),
        device_id: request.device_id.clone(),
    };
    let _ = run(move || SyncFeedStore::new(db).verify_session(&session)).await?;
    let mut results = Vec::new();
    for operation in request.operations {
        let id = operation.operation_id.clone();
        let store = SyncStore::new(ctx.db.clone());
        let digest = operation.request_hash()?;
        if let Some(outcome) = store.rejected(
            &request.identity,
            &request.device_id,
            &id,
            Some(&digest),
            None,
        )? {
            results.push(outcome);
            continue;
        }
        let result = if operation.kind.starts_with("memo.") {
            ctx.memo_manager
                .push_sync(&request.identity, &request.device_id, &operation)
                .await
        } else if operation.kind.starts_with("reader.bookmark.")
            || operation.kind.starts_with("reader.book.")
            || operation.kind == "reader.position.record"
        {
            reader::push(
                ctx.clone(),
                request.identity.clone(),
                request.device_id.clone(),
                operation,
            )
            .await
        } else {
            crate::core::tasks::sync::push_task_command(
                ctx.task_service.clone(),
                ctx.db.clone(),
                request.identity.clone(),
                request.device_id.clone(),
                operation,
            )
            .await
        };
        match result {
            Ok(receipt) => results.push(SyncPushResult {
                operation_id: id,
                status: "accepted".into(),
                receipt: Some(receipt),
                error_code: None,
                message: None,
            }),
            Err(error) => {
                let code = error.error_code();
                let status = match code {
                    "CONFLICT" | "ENTITY_DELETED" => "conflict",
                    "COMMAND_UNSUPPORTED" => "unsupported",
                    "DEPENDENCY_PENDING" | "INTERNAL_ERROR" => "deferred",
                    _ => "rejected",
                };
                let outcome = SyncPushResult {
                    operation_id: id.clone(),
                    status: status.into(),
                    receipt: None,
                    error_code: Some(code.into()),
                    message: Some(error.to_string()),
                };
                if request.durable_failures
                    && matches!(
                        code,
                        "CONFLICT" | "ENTITY_DELETED" | "VALIDATION_FAILED" | "BOOK_REMOVED"
                    )
                {
                    results.push(
                        store
                            .rejected(
                                &request.identity,
                                &request.device_id,
                                &id,
                                Some(&digest),
                                Some(&outcome),
                            )?
                            .unwrap_or(outcome),
                    );
                } else {
                    results.push(outcome);
                }
            }
        }
    }
    Ok(Json(SyncPushResponse {
        identity: request.identity,
        results,
    }))
}
