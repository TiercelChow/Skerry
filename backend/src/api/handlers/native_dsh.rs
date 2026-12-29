use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::core::native_dsh::DshStatus;
use crate::error::SkerryError;
use crate::AppContext;

pub(crate) fn local_mutation(headers: &HeaderMap) -> Result<(), SkerryError> {
    let refused =
        || SkerryError::KnowledgeValidation("原生连接和凭据设置仅接受本机应用来源的操作".into());
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .ok_or_else(refused)?;
    let authority = reqwest::Url::parse(&format!("http://{host}")).map_err(|_| refused())?;
    let local = match authority.host_str() {
        Some("localhost") => true,
        Some(value) => value
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback()),
        None => false,
    };
    if !local
        || authority.path() != "/"
        || !authority.username().is_empty()
        || authority.password().is_some()
    {
        return Err(refused());
    }
    if let Some(origin) = headers.get(header::ORIGIN) {
        let origin = origin
            .to_str()
            .ok()
            .and_then(|value| reqwest::Url::parse(value).ok())
            .ok_or_else(refused)?;
        if !matches!(origin.scheme(), "http" | "https")
            || origin.path() != "/"
            || origin.query().is_some()
            || origin.fragment().is_some()
            || origin.username() != ""
            || origin.password().is_some()
            || origin.host_str() != authority.host_str()
            || origin.port_or_known_default() != authority.port_or_known_default()
        {
            return Err(refused());
        }
    }
    Ok(())
}

pub async fn status(State(ctx): State<Arc<AppContext>>) -> Json<DshStatus> {
    Json(ctx.native_dsh.status(ctx.config.server.port).await)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectRequest {
    pub url: String,
}

pub async fn connect(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    Json(request): Json<ConnectRequest>,
) -> Result<Json<DshStatus>, SkerryError> {
    local_mutation(&headers)?;
    let url = reqwest::Url::parse(&request.url)
        .map_err(|_| SkerryError::KnowledgeValidation("dsh 地址格式无效".into()))?;
    if url.port_or_known_default() == Some(ctx.config.server.port) {
        return Err(SkerryError::KnowledgeValidation(
            "请填写 dsh 自身监听的地址，不能填写 Skerry 的地址".into(),
        ));
    }
    ctx.native_dsh.save_connection(&request.url)?;
    Ok(Json(ctx.native_dsh.status(ctx.config.server.port).await))
}

pub async fn start(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
) -> Result<Json<DshStatus>, SkerryError> {
    local_mutation(&headers)?;
    let endpoint = format!(
        "http://127.0.0.1:{}/v1/mcp/knowledge",
        ctx.config.server.port
    );
    let connection = ctx.knowledge_mcp.bootstrap_native_connection(&endpoint)?;
    let data_dir = ctx
        .db
        .database_path()
        .parent()
        .ok_or_else(|| SkerryError::ConfigError("数据目录无效".into()))?;
    let import_patch = if ctx
        .native_dsh
        .status(ctx.config.server.port)
        .await
        .reachable
    {
        None
    } else {
        crate::core::native_model_import::prepare_native_model_import(
            ctx.book_wiki_service.store(),
            data_dir,
        )?
    };
    Ok(Json(
        ctx.native_dsh
            .start(
                ctx.config.server.port,
                ctx.native_skills.root(),
                &connection.url,
                &connection.headers,
                import_patch.as_deref(),
            )
            .await?,
    ))
}

pub async fn restart(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
) -> Result<Json<DshStatus>, SkerryError> {
    local_mutation(&headers)?;
    let endpoint = format!(
        "http://127.0.0.1:{}/v1/mcp/knowledge",
        ctx.config.server.port
    );
    let connection = ctx.knowledge_mcp.bootstrap_native_connection(&endpoint)?;
    let data_dir = ctx
        .db
        .database_path()
        .parent()
        .ok_or_else(|| SkerryError::ConfigError("数据目录无效".into()))?;
    let import_patch = crate::core::native_model_import::prepare_native_model_import(
        ctx.book_wiki_service.store(),
        data_dir,
    )?;
    Ok(Json(
        ctx.native_dsh
            .restart(
                ctx.config.server.port,
                ctx.native_skills.root(),
                &connection.url,
                &connection.headers,
                import_patch.as_deref(),
            )
            .await?,
    ))
}

/// Credentials are returned only on this explicit setup action, never with passive status checks.
pub async fn mcp_config(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
) -> Result<Json<Value>, SkerryError> {
    local_mutation(&headers)?;
    let endpoint = format!(
        "http://127.0.0.1:{}/v1/mcp/knowledge",
        ctx.config.server.port
    );
    let connection = ctx.knowledge_mcp.bootstrap_native_connection(&endpoint)?;
    Ok(Json(json!({
        "serverName":"skerry","transport":"streamable-http","url":connection.url,"headers":connection.headers,
        "skills_directory":ctx.native_skills.root(),
        "plugin":{"id":"skerry-knowledge","name":"@deepseek-ai/dsh-mcp-client","config":{
            "serverName":"skerry","transport":"streamable-http","url":connection.url,"headers":connection.headers
        }},
        "skills_plugin":{"id":"skerry-skills","name":"@deepseek-ai/dsh-skill-filesystem","config":{
            "providerName":"skerry","includeDefaultRoots":false,"customSkillDirs":[ctx.native_skills.root()],"watch":true
        }}
    })))
}

pub async fn bare_mount() -> Redirect {
    Redirect::permanent("/dsh/")
}

pub async fn proxy(State(ctx): State<Arc<AppContext>>, request: Request) -> Response {
    ctx.native_dsh.proxy(request).await
}

pub async fn retired_agent_endpoint() -> Response {
    (StatusCode::GONE, Json(json!({"error":{"code":"AGENT_EXECUTION_RETIRED","message":"Agent 执行已交由原生 dsh，请打开 Agent 工作台；Skerry 不再启动独立阶段会话。"}}))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_native_admin_refuses_matching_hostile_origin_and_accepts_local() {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, "evil.example:9876".parse().unwrap());
        headers.insert(header::ORIGIN, "http://evil.example:9876".parse().unwrap());
        assert!(local_mutation(&headers).is_err());
        headers.insert(header::HOST, "127.0.0.1:9876".parse().unwrap());
        assert!(local_mutation(&headers).is_err());
        headers.insert(header::ORIGIN, "http://127.0.0.1:9876".parse().unwrap());
        assert!(local_mutation(&headers).is_ok());
        headers.insert(header::ORIGIN, "ftp://127.0.0.1:9876".parse().unwrap());
        assert!(local_mutation(&headers).is_err());
    }
}
