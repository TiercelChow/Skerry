use crate::{
    core::knowledge_mcp::{KnowledgeMcpHandler, NativeKnowledgeConnection},
    error::SkerryError,
    AppContext,
};
use axum::{
    extract::{Path, Request, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rmcp::transport::streamable_http_server::{
    session::never::NeverSessionManager, StreamableHttpServerConfig, StreamableHttpService,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

/// Authentication happens before SDK parsing and on every HTTP request. No Run state exists here.
pub async fn knowledge_mcp(State(ctx): State<Arc<AppContext>>, request: Request) -> Response {
    serve(ctx.knowledge_mcp.clone(), request).await
}
pub(crate) async fn serve(
    service: Arc<crate::core::knowledge_mcp::KnowledgeMcpService>,
    request: Request,
) -> Response {
    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|v| !v.is_empty());
    let Some(token) = token else {
        return unauthorized();
    };
    if service.validate_token(token).is_err() {
        return unauthorized();
    }
    let handler = KnowledgeMcpHandler {
        service,
        token: token.to_string(),
    };
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .enforce_origin_validation();
    let transport = StreamableHttpService::new(
        move || Ok(handler.clone()),
        Arc::new(NeverSessionManager::default()),
        config,
    );
    transport.handle(request).await.map(axum::body::Body::new)
}
fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(
            header::WWW_AUTHENTICATE,
            "Bearer realm=\"skerry-knowledge\"",
        )],
        Json(json!({"error":"MCP connection credential missing, invalid or revoked"})),
    )
        .into_response()
}
pub async fn list_connections(
    State(ctx): State<Arc<AppContext>>,
) -> Result<Json<Value>, SkerryError> {
    Ok(Json(
        json!({"connections":ctx.knowledge_mcp.list_connections()?}),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateConnectionRequest {
    pub label: String,
    pub allowed_base_ids: Vec<String>,
}
pub async fn create_connection(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    Json(request): Json<CreateConnectionRequest>,
) -> Result<Json<NativeKnowledgeConnection>, SkerryError> {
    super::native_dsh::local_mutation(&headers)?;
    Ok(Json(ctx.knowledge_mcp.create_connection(
        &request.label,
        request.allowed_base_ids,
    )?))
}
pub async fn rotate_connection(
    State(ctx): State<Arc<AppContext>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<NativeKnowledgeConnection>, SkerryError> {
    super::native_dsh::local_mutation(&headers)?;
    Ok(Json(ctx.knowledge_mcp.rotate_connection(&id)?))
}
pub async fn revoke_connection(
    State(ctx): State<Arc<AppContext>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, SkerryError> {
    super::native_dsh::local_mutation(&headers)?;
    ctx.knowledge_mcp.revoke_connection(&id)?;
    Ok(StatusCode::NO_CONTENT)
}
