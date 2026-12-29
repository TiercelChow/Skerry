use std::net::IpAddr;
use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::http::header::HOST;
use axum::http::{HeaderValue, Method};
use axum::routing::{any, get, post};
use axum::Router;
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use tower_http::trace::TraceLayer;

use crate::api::handlers::health::health_check;
use crate::api::handlers::knowledge_artifact::download_knowledge_artifact;
use crate::api::handlers::knowledge_backup::{
    download_knowledge_backup, upload_and_restore_knowledge_backup,
};
use crate::api::handlers::knowledge_export::download_book_wiki_export;
use crate::api::handlers::reader_file::{reader_locations, serve_reader_file};
use crate::api::handlers::tool_handler::{call_tool, list_tools};
use crate::api::handlers::upload::{serve_image, serve_thumbnail, upload_images};
use crate::api::handlers::{knowledge_mcp, native_dsh, native_skills};
use crate::frontend_assets;
use crate::AppContext;

fn parse_extra_cors_origins(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(|item| item.trim_end_matches('/').to_ascii_lowercase())
        .collect()
}

fn is_loopback_origin(origin: &reqwest::Url) -> bool {
    match origin.host_str() {
        Some("localhost") => true,
        Some(host) => host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback()),
        None => false,
    }
}

fn is_same_origin_as_host(origin: &reqwest::Url, host_header: &str) -> bool {
    let trimmed = host_header.trim();
    if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('@') {
        return false;
    }
    let Ok(host_url) = reqwest::Url::parse(&format!("{}://{trimmed}/", origin.scheme())) else {
        return false;
    };
    if origin.host_str() != host_url.host_str() {
        return false;
    }
    match host_url.port() {
        Some(port) => origin.port_or_known_default() == Some(port),
        None => origin.port().is_none(),
    }
}

fn is_allowed_cors_origin(
    origin_raw: &str,
    host_header: Option<&str>,
    extra_origins: &[String],
) -> bool {
    let Ok(origin) = reqwest::Url::parse(origin_raw.trim()) else {
        return false;
    };
    if !matches!(origin.scheme(), "http" | "https")
        || origin.path() != "/"
        || origin.query().is_some()
        || origin.fragment().is_some()
        || !origin.username().is_empty()
        || origin.password().is_some()
    {
        return false;
    }
    if is_loopback_origin(&origin) {
        return true;
    }
    if let Some(host) = host_header {
        if is_same_origin_as_host(&origin, host) {
            return true;
        }
    }
    let normalized = origin.origin().ascii_serialization().to_ascii_lowercase();
    extra_origins.iter().any(|allowed| allowed == &normalized)
}

/// Create the application router with all routes, middleware, and fallbacks.
pub fn create_router(ctx: Arc<AppContext>) -> Router {
    // Restrict CORS to loopback origins (dev servers), same-origin requests, and explicit
    // SKERRY__SERVER__CORS_ORIGINS entries so untrusted web pages cannot read local files.
    let extra_origins = Arc::new(parse_extra_cors_origins(
        ctx.config.server.cors_origins.as_deref(),
    ));
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(
            move |origin: &HeaderValue, request_parts: &axum::http::request::Parts| {
                let Ok(origin_str) = origin.to_str() else {
                    return false;
                };
                let host_header = request_parts
                    .headers
                    .get(HOST)
                    .and_then(|value| value.to_str().ok());
                is_allowed_cors_origin(origin_str, host_header, &extra_origins)
            },
        ))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers(Any);

    // API routes under /v1 prefix.
    let api_routes = Router::new()
        .route("/health", get(health_check))
        .route(
            "/home/overview",
            get(crate::api::handlers::home::home_overview),
        )
        .route(
            "/timeline/memos/:id",
            get(crate::api::handlers::home::home_memo),
        )
        .route("/tools", get(list_tools))
        .route("/tools/call", post(call_tool))
        .route("/upload/images", post(upload_images))
        .layer(DefaultBodyLimit::max(50 * 1024 * 1024)) // 50MB for image uploads
        .route("/timeline/images/*path", get(serve_image))
        .route("/timeline/thumbnails/*path", get(serve_thumbnail))
        // Compatibility URLs for existing records; both now read local assets only.
        .route("/vault/images/*path", get(serve_image))
        .route("/vault/thumbnails/*path", get(serve_thumbnail))
        .route("/reader/raw", get(serve_reader_file))
        .route("/reader/locations", get(reader_locations))
        .route(
            "/reader/epub/:id/metadata",
            get(crate::api::handlers::reader_epub::metadata),
        )
        .route(
            "/reader/epub/:id/:token/*entry",
            get(crate::api::handlers::reader_epub::resource),
        )
        .route(
            "/tasks/:task_id/attachments",
            get(crate::api::handlers::task_attachment::list)
                .post(crate::api::handlers::task_attachment::upload)
                .layer(DefaultBodyLimit::max(51 * 1024 * 1024)),
        )
        .route(
            "/tasks/attachments/:id",
            get(crate::api::handlers::task_attachment::download)
                .delete(crate::api::handlers::task_attachment::remove),
        )
        .route(
            "/knowledge/agent-mcp",
            any(native_dsh::retired_agent_endpoint),
        )
        .route(
            "/knowledge/chat/stream",
            any(native_dsh::retired_agent_endpoint),
        )
        .nest(
            "/knowledge/bases/:base_id/topics",
            crate::api::handlers::wiki_topics::routes(),
        )
        .route(
            "/knowledge/artifacts/:artifact_id",
            get(download_knowledge_artifact),
        )
        .route(
            "/knowledge/artifacts/:artifact_id/presentation",
            any(native_dsh::retired_agent_endpoint),
        )
        .route(
            "/knowledge/tasks/:task_id/presentation-outline",
            any(native_dsh::retired_agent_endpoint),
        )
        .route(
            "/knowledge/backups/:filename",
            get(download_knowledge_backup),
        )
        .route(
            "/knowledge/backups/restore/upload",
            post(upload_and_restore_knowledge_backup)
                .layer(DefaultBodyLimit::max(2 * 1024 * 1024 * 1024)),
        )
        .route(
            "/knowledge/bases/:base_id/export/:format",
            get(download_book_wiki_export),
        )
        .route(
            "/knowledge/skills/import",
            any(native_dsh::retired_agent_endpoint),
        )
        .route("/dsh", get(native_dsh::status).put(native_dsh::connect))
        .route("/dsh/start", post(native_dsh::start))
        .route("/dsh/restart", post(native_dsh::restart))
        .route("/dsh/mcp-config", get(native_dsh::mcp_config))
        .route("/dsh/skills", get(native_skills::list))
        .route(
            "/dsh/skills/import",
            post(native_skills::import).layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
        )
        .route(
            "/dsh/skills/:slug",
            get(native_skills::get)
                .put(native_skills::save)
                .layer(DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
        .route("/dsh/skills/:slug/export", get(native_skills::export))
        .route("/dsh/skills/:slug/rollback", post(native_skills::rollback))
        .route("/mcp/knowledge", any(knowledge_mcp::knowledge_mcp))
        .route(
            "/mcp/connections",
            get(knowledge_mcp::list_connections).post(knowledge_mcp::create_connection),
        )
        .route(
            "/mcp/connections/:id",
            axum::routing::delete(knowledge_mcp::revoke_connection),
        )
        .route(
            "/mcp/connections/:id/rotate",
            post(knowledge_mcp::rotate_connection),
        )
        .with_state(ctx.clone());

    // Compose the main router with middleware.
    let dsh_proxy = Router::new()
        .route("/dsh", get(native_dsh::bare_mount))
        .route("/dsh/", any(native_dsh::proxy))
        .route("/dsh/*path", any(native_dsh::proxy))
        .with_state(ctx.clone());
    let app = Router::new()
        .merge(dsh_proxy)
        .nest(
            "/v1/offline",
            crate::api::handlers::offline::router(ctx.clone()),
        )
        .nest("/v2/sync", crate::api::handlers::sync::router(ctx.clone()))
        .nest("/v1", api_routes)
        .layer(cors)
        .layer(TraceLayer::new_for_http().make_span_with(|request: &axum::extract::Request| {
            tracing::info_span!("http", method = %request.method(), path = request.uri().path())
        }));

    // Serve embedded frontend assets as the fallback (SPA routing).
    tracing::info!("Serving embedded frontend assets");
    app.fallback(serve_frontend_asset)
}

/// Fallback handler — serves embedded frontend files (SPA routing).
async fn serve_frontend_asset(req: axum::extract::Request) -> axum::response::Response {
    let path = req.uri().path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    frontend_assets::serve_asset(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::header::{ACCESS_CONTROL_ALLOW_ORIGIN, ORIGIN};
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    #[tokio::test]
    async fn test_cors_blocks_untrusted_external_origin() {
        let (ctx, _dir, _vault) = crate::AppContext::for_test();
        let app = create_router(ctx);
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/v1/health")
                    .header(HOST, "127.0.0.1:9876")
                    .header(ORIGIN, "https://evil.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            response
                .headers()
                .get(ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_none(),
            "untrusted external origin must not receive ACAO header"
        );
    }

    #[tokio::test]
    async fn test_cors_allows_loopback_dev_origin() {
        let (ctx, _dir, _vault) = crate::AppContext::for_test();
        let app = create_router(ctx);
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/v1/health")
                    .header(HOST, "127.0.0.1:9876")
                    .header(ORIGIN, "http://localhost:5173")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(ACCESS_CONTROL_ALLOW_ORIGIN).unwrap(),
            "http://localhost:5173"
        );
    }

    #[tokio::test]
    async fn test_cors_allows_same_origin_lan_and_blocks_cross_origin_lan() {
        let (ctx, _dir, _vault) = crate::AppContext::for_test();
        let app = create_router(ctx);

        let same_origin = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/health")
                    .header(HOST, "192.168.1.20:9876")
                    .header(ORIGIN, "http://192.168.1.20:9876")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            same_origin
                .headers()
                .get(ACCESS_CONTROL_ALLOW_ORIGIN)
                .unwrap(),
            "http://192.168.1.20:9876"
        );

        let cross_origin = app
            .oneshot(
                Request::builder()
                    .uri("/v1/health")
                    .header(HOST, "192.168.1.20:9876")
                    .header(ORIGIN, "http://192.168.1.99:8080")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(cross_origin
            .headers()
            .get(ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none());
    }
}
