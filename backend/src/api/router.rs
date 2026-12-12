use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::routing::{any, get, post};
use axum::Router;
use tower_http::cors::{Any, CorsLayer};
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

/// Create the application router with all routes, middleware, and fallbacks.
pub fn create_router(ctx: Arc<AppContext>) -> Router {
    // CORS — permissive for local development (allow all origins).
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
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
