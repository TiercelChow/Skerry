pub mod api;
pub mod config;
pub mod core;
pub mod daemon;
pub mod error;
mod frontend_assets;
pub mod infra;
pub mod models;
pub mod paths;
pub mod startup_migration;
pub mod timeline_migration;
pub mod tools;

use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::signal;
use tokio::sync::oneshot;

use crate::config::AppConfig;
use crate::core::book_wiki::BookWikiService;
use crate::core::code_repo::manager::{RepoManager, RepoManagerConfig};
use crate::core::code_repo::note_linker::NoteLinker;
use crate::core::knowledge_mcp::KnowledgeMcpService;
use crate::core::native_dsh::NativeDsh;
use crate::core::native_skills::NativeSkillStore;
use crate::core::tasks::TaskService;
use crate::core::timeline::store::TimelineStore;
use crate::core::timeline::{MemoManager, TimelineConfig, TimelineService};
use crate::infra::book_wiki_store::BookWikiStore;
use crate::infra::sqlite_store::SqliteStore;
use crate::infra::task_index_store::SqliteTaskIndexStore;
use crate::infra::timeline_images::{TimelineImages, DEFAULT_CACHE_BYTES};
use crate::tools::handlers::register_all_tools;
use crate::tools::registry::ToolRegistry;

pub const BRAND_SLOGAN: &str = "Your private sanctuary of clarity.";

/// Default maximum log size (10 MB) before rotating `skerry.log` -> `skerry.log.1`.
pub const DEFAULT_MAX_LOG_BYTES: u64 = 10 * 1024 * 1024;

/// Rotate `log_path` to `<name>.1` when its size reaches `max_bytes`.
pub fn rotate_log_if_needed(log_path: &std::path::Path, max_bytes: u64) {
    if max_bytes == 0 {
        return;
    }
    let Ok(meta) = std::fs::metadata(log_path) else {
        return;
    };
    if meta.len() < max_bytes {
        return;
    }
    let Some(file_name) = log_path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    let backup = log_path.with_file_name(format!("{file_name}.1"));
    let _ = std::fs::remove_file(&backup);
    let _ = std::fs::rename(log_path, &backup);
}

/// Whether a configured bind host exposes Skerry beyond the local loopback interface.
pub fn is_lan_enabled_host(host: &str) -> bool {
    let trimmed = host.trim();
    match trimmed.parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_unspecified() || !ip.is_loopback(),
        Err(_) => !trimmed.eq_ignore_ascii_case("localhost"),
    }
}

/// Application shared context — injected into all handlers.
pub struct AppContext {
    pub config: Arc<AppConfig>,
    pub components: Arc<std::sync::Mutex<ComponentStatus>>,
    pub tool_registry: Arc<ToolRegistry>,
    pub db: Arc<SqliteStore>,
    pub repo_manager: Arc<RepoManager>,
    pub note_linker: Arc<NoteLinker>,
    pub timeline_service: Arc<TimelineService>,
    pub memo_manager: Arc<MemoManager>,
    pub task_service: Arc<TaskService>,
    pub book_wiki_service: Arc<BookWikiService>,
    pub native_dsh: Arc<NativeDsh>,
    pub knowledge_mcp: Arc<KnowledgeMcpService>,
    pub native_skills: Arc<NativeSkillStore>,
    /// Server start time — used to compute uptime in health endpoint.
    pub start_time: chrono::DateTime<chrono::Utc>,
}

struct NativeServices {
    dsh: Arc<NativeDsh>,
    mcp: Arc<KnowledgeMcpService>,
    skills: Arc<NativeSkillStore>,
}

impl NativeServices {
    fn new(db: Arc<SqliteStore>) -> Result<Self, error::SkerryError> {
        let directory = db
            .database_path()
            .parent()
            .ok_or_else(|| error::SkerryError::ConfigError("数据目录无效".into()))?;
        let store = BookWikiStore::new(db.clone());
        let skills = Arc::new(NativeSkillStore::new(directory.join("skills"))?);
        skills.migrate_legacy(&store)?;
        Ok(Self {
            dsh: Arc::new(NativeDsh::new(directory)?),
            mcp: Arc::new(KnowledgeMcpService::new(store, directory)?),
            skills,
        })
    }
}

/// Tracks which components are operational.
#[derive(Debug, Clone, Default)]
pub struct ComponentStatus {
    pub server: String,
    pub sqlite: String,
    pub timeline: String,
    pub code_repo: String,
}

/// Resolve the configured server port (including DB saved override).
pub fn resolve_configured_port() -> u16 {
    resolve_configured_port_with_config(None)
}

/// Resolve the configured server port from optional config file + env + DB override.
pub fn resolve_configured_port_with_config(config_path: Option<&std::path::Path>) -> u16 {
    let mut config = AppConfig::load_with_path(config_path).unwrap_or_default();
    if let Ok(db) = SqliteStore::new(&config.storage.db_path) {
        if let Ok(Some(saved_json)) = db.get_state("system_config") {
            if let Ok(saved) = serde_json::from_str::<serde_json::Value>(&saved_json) {
                if let Some(p) = saved
                    .get("server")
                    .and_then(|s| s.get("port"))
                    .and_then(|v| v.as_u64())
                {
                    config.server.port = p as u16;
                }
            }
        }
    }
    config.server.port
}

/// Resolve the configured bind host (including DB saved override).
pub fn resolve_configured_host() -> String {
    let mut config = AppConfig::load().unwrap_or_default();
    if let Ok(db) = SqliteStore::new(&config.storage.db_path) {
        if let Ok(Some(saved_json)) = db.get_state("system_config") {
            if let Ok(saved) = serde_json::from_str::<serde_json::Value>(&saved_json) {
                if let Some(h) = saved
                    .get("server")
                    .and_then(|s| s.get("host"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    config.server.host = h.to_string();
                }
            }
        }
    }
    config.server.host
}

/// Persist the server bind host (e.g. `127.0.0.1` or `0.0.0.0`) into `system_config`.
pub fn set_configured_host(host: &str) -> Result<(), error::SkerryError> {
    let config = AppConfig::load().unwrap_or_default();
    let db = SqliteStore::new(&config.storage.db_path)?;
    set_configured_host_in_db(&db, host)
}

fn set_configured_host_in_db(db: &SqliteStore, host: &str) -> Result<(), error::SkerryError> {
    let mut saved: serde_json::Value = db
        .get_state("system_config")?
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if !saved.is_object() {
        saved = serde_json::json!({});
    }
    if !saved["server"].is_object() {
        saved["server"] = serde_json::json!({});
    }
    saved["server"]["host"] = serde_json::Value::String(host.to_string());
    db.set_state("system_config", &saved.to_string())
}

/// Run the full Skerry HTTP server with optional lifecycle channels.
///
/// - `ready_tx`: fired immediately after TCP bind succeeds with the bound `SocketAddr`.
/// - `shutdown_rx`: if triggered, initiates graceful Axum shutdown (in addition to Ctrl+C / SIGTERM).
pub async fn run_server_managed(
    host_override: Option<String>,
    port_override: Option<u16>,
    ready_tx: Option<oneshot::Sender<SocketAddr>>,
    shutdown_rx: Option<oneshot::Receiver<()>>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_server_with_config(None, host_override, port_override, ready_tx, shutdown_rx).await
}

/// Run the full Skerry HTTP server with an optional explicit TOML config file path.
pub async fn run_server_with_config(
    config_path: Option<std::path::PathBuf>,
    host_override: Option<String>,
    port_override: Option<u16>,
    ready_tx: Option<oneshot::Sender<SocketAddr>>,
    shutdown_rx: Option<oneshot::Receiver<()>>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing::info!("Skerry 启动中... ({})", BRAND_SLOGAN);

    let start_time = chrono::Utc::now();

    let mut config = if let Some(path) = config_path.as_deref() {
        AppConfig::load_with_path(Some(path))?
    } else {
        AppConfig::load().unwrap_or_else(|e| {
            tracing::warn!("配置加载失败: {e}，使用默认配置");
            AppConfig::default()
        })
    };

    let mut components = ComponentStatus {
        server: "ok".to_string(),
        sqlite: "pending".to_string(),
        timeline: "pending".to_string(),
        code_repo: "pending".to_string(),
    };
    let db = match SqliteStore::new_with_backup_retention(
        &config.storage.db_path,
        config.storage.backup_retention,
    ) {
        Ok(store) => {
            components.sqlite = "ok".to_string();
            tracing::info!("SQLite 初始化成功: {:?}", config.storage.db_path);
            Arc::new(store)
        }
        Err(e) => {
            tracing::error!("SQLite 初始化失败: {e}");
            return Err(format!("SQLite 初始化失败: {e}").into());
        }
    };

    if let Ok(Some(saved_json)) = db.get_state("system_config") {
        if let Ok(saved) = serde_json::from_str::<serde_json::Value>(&saved_json) {
            if let Some(srv) = saved.get("server") {
                if let Some(h) = srv
                    .get("host")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    config.server.host = h.to_string();
                }
                if let Some(p) = srv.get("port").and_then(|v| v.as_u64()) {
                    config.server.port = p as u16;
                }
            }
            if let Some(llm) = saved.get("llm") {
                if let Some(p) = llm.get("provider").and_then(|v| v.as_str()) {
                    config.llm.provider = p.to_string();
                }
                if let Some(m) = llm.get("model").and_then(|v| v.as_str()) {
                    config.llm.model = m.to_string();
                }
                if let Some(k) = llm
                    .get("api_key")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    config.llm.api_key = Some(k.to_string());
                }
                if let Some(k) = llm
                    .get("api_key_env")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    config.llm.api_key_env = Some(k.to_string());
                }
                if let Some(u) = llm
                    .get("base_url")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    config.llm.base_url = Some(u.to_string());
                }
                if let Some(t) = llm.get("max_tokens").and_then(|v| v.as_u64()) {
                    config.llm.max_tokens = t as u32;
                }
                if let Some(t) = llm.get("temperature").and_then(|v| v.as_f64()) {
                    config.llm.temperature = t;
                }
            }
            tracing::info!("已从数据库加载保存的配置");
        }
    }

    if let Some(h) = host_override {
        config.server.host = h;
    }
    if let Some(p) = port_override {
        config.server.port = p;
    }

    let host: std::net::IpAddr = config
        .server
        .host
        .parse()
        .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST));
    let addr = SocketAddr::new(host, config.server.port);
    tracing::info!("配置加载完成: {}:{}", addr.ip(), addr.port());

    let image_root = paths::timeline_dir(&config.storage.db_path);
    let cache_budget = db
        .get_state("timeline_cache_limit_bytes")?
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_CACHE_BYTES);
    let images = Arc::new(TimelineImages::new(db.clone(), image_root, cache_budget)?);
    let legacy_directory = db
        .get_state("timeline_legacy_directory")?
        .or_else(|| {
            db.get_state("system_config")
                .ok()
                .flatten()
                .and_then(|value| serde_json::from_str::<serde_json::Value>(&value).ok())
                .and_then(|v| {
                    v.get("vault")?
                        .get("path")?
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                })
        })
        .or_else(|| {
            config
                .legacy_vault
                .path
                .to_str()
                .filter(|p| !p.is_empty())
                .map(str::to_string)
        });
    if let Some(path) = &legacy_directory {
        db.set_state("timeline_legacy_directory", path)?;
    }
    if let Some(saved) = db.get_state("system_config")? {
        let mut value: serde_json::Value = serde_json::from_str(&saved)?;
        if let Some(object) = value.as_object_mut() {
            object.remove("obsidian");
            object.remove("vault");
        }
        db.set_state("system_config", &value.to_string())?;
    }
    let maintenance_images = images.clone();
    let maintenance_task = tokio::spawn(async move {
        if let Err(error) = maintenance_images.maintain().await {
            tracing::warn!(%error, "启动图片存储维护失败，将自动重试");
        }
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(300));
        loop {
            interval.tick().await;
            if let Err(error) = maintenance_images.maintain().await {
                tracing::warn!(%error, "图片存储维护失败，将自动重试");
            }
        }
    });

    let repo_manager = Arc::new(RepoManager::new(db.clone(), RepoManagerConfig::default()));
    let note_linker = Arc::new(NoteLinker::new(db.clone()));
    let timeline_store = Arc::new(TimelineStore::new(db.clone()));
    let timeline_service = Arc::new(TimelineService::new(
        timeline_store,
        TimelineConfig::default(),
    ));
    let memo_manager = Arc::new(MemoManager::new(db.clone(), images.clone()));
    if let Err(error) =
        infra::task_attachments::TaskAttachmentStore::new(db.clone()).recover_interrupted()
    {
        tracing::warn!(%error, "未完成附件清理稍后重试");
    }
    let task_service = Arc::new(TaskService::new(Arc::new(SqliteTaskIndexStore::new(
        db.clone(),
    ))));
    let book_wiki_service = Arc::new(BookWikiService::new(BookWikiStore::new(db.clone())));
    let native = NativeServices::new(db.clone())?;

    let tool_registry = Arc::new(ToolRegistry::new());
    let ctx = Arc::new(AppContext {
        config: Arc::new(config),
        components: Arc::new(std::sync::Mutex::new(components)),
        tool_registry: tool_registry.clone(),
        db: db.clone(),
        repo_manager,
        note_linker,
        timeline_service,
        memo_manager,
        task_service,
        book_wiki_service,
        native_dsh: native.dsh,
        knowledge_mcp: native.mcp,
        native_skills: native.skills,
        start_time,
    });
    register_all_tools(&tool_registry, ctx.clone()).await;
    tracing::info!("已注册 {} 个工具", ctx.tool_registry.count().await);

    let app = api::router::create_router(ctx);
    let listener = match TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) => {
            maintenance_task.abort();
            tracing::error!("绑定地址失败: {e}");
            daemon::remove_own_pid();
            return Err(format!("绑定地址 {addr} 失败: {e}").into());
        }
    };
    let bound_addr = listener.local_addr().unwrap_or(addr);
    tracing::info!("服务已启动: http://{}", bound_addr);

    let _ = daemon::write_pid();
    if let Some(tx) = ready_tx {
        let _ = tx.send(bound_addr);
    }

    let serve_result = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal(shutdown_rx))
        .await;

    maintenance_task.abort();
    daemon::remove_own_pid();

    if let Err(e) = serve_result {
        tracing::error!("服务运行失败: {e}");
        return Err(format!("服务运行失败: {e}").into());
    }

    tracing::info!("Skerry 已关闭");
    Ok(())
}

async fn shutdown_signal(shutdown_rx: Option<oneshot::Receiver<()>>) {
    let ctrl_c = async {
        let _ = signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
            sig.recv().await;
        } else {
            std::future::pending::<()>().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    let external = async move {
        match shutdown_rx {
            Some(rx) => {
                let _ = rx.await;
            }
            None => std::future::pending::<()>().await,
        }
    };

    tokio::select! {
        _ = ctrl_c => tracing::info!("收到 Ctrl+C 信号"),
        _ = terminate => tracing::info!("收到 SIGTERM 信号"),
        _ = external => tracing::info!("收到桌面端停止信号"),
    }
}

#[cfg(test)]
mod test_helpers {
    use super::*;

    impl AppContext {
        pub fn for_test() -> (Arc<Self>, tempfile::TempDir, std::path::PathBuf) {
            let dir = tempfile::tempdir().expect("tempdir creation");
            let vault_path = dir.path().join("vault");
            std::fs::create_dir_all(&vault_path).expect("vault dir creation");

            let mut config = AppConfig::default();
            config.storage.db_path = dir.path().join("test.db");
            let db =
                Arc::new(SqliteStore::new(&dir.path().join("test.db")).expect("SQLite creation"));
            let repo_manager = Arc::new(RepoManager::new(db.clone(), RepoManagerConfig::default()));
            let note_linker = Arc::new(NoteLinker::new(db.clone()));
            let timeline_store = Arc::new(TimelineStore::new(db.clone()));
            let timeline_service = Arc::new(TimelineService::new(
                timeline_store,
                TimelineConfig::default(),
            ));
            let memo_manager = Arc::new(MemoManager::new(
                db.clone(),
                Arc::new(
                    TimelineImages::new(
                        db.clone(),
                        dir.path().join("timeline"),
                        DEFAULT_CACHE_BYTES,
                    )
                    .expect("local image store"),
                ),
            ));
            let task_service = Arc::new(TaskService::new(Arc::new(SqliteTaskIndexStore::new(
                db.clone(),
            ))));
            let book_wiki_service = Arc::new(BookWikiService::new(BookWikiStore::new(db.clone())));
            let native = NativeServices::new(db.clone()).expect("native integration files");

            let ctx = Arc::new(AppContext {
                config: Arc::new(config),
                components: Arc::new(std::sync::Mutex::new(ComponentStatus::default())),
                tool_registry: Arc::new(ToolRegistry::new()),
                db: db.clone(),
                repo_manager,
                note_linker,
                timeline_service,
                memo_manager,
                task_service,
                book_wiki_service,
                native_dsh: native.dsh,
                knowledge_mcp: native.mcp,
                native_skills: native.skills,
                start_time: chrono::Utc::now(),
            });

            (ctx, dir, vault_path)
        }
    }

    #[test]
    fn test_rotate_log_if_needed_rotates_oversized_file() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("skerry.log");
        std::fs::write(&log, b"0123456789abcdef").unwrap();
        rotate_log_if_needed(&log, 100);
        assert!(log.exists());
        assert!(!dir.path().join("skerry.log.1").exists());

        rotate_log_if_needed(&log, 10);
        assert!(!log.exists());
        assert_eq!(
            std::fs::read(dir.path().join("skerry.log.1")).unwrap(),
            b"0123456789abcdef"
        );
    }

    #[test]
    fn test_is_lan_enabled_host_distinguishes_loopback_and_lan() {
        assert!(!is_lan_enabled_host("127.0.0.1"));
        assert!(!is_lan_enabled_host("::1"));
        assert!(!is_lan_enabled_host("localhost"));
        assert!(is_lan_enabled_host("0.0.0.0"));
        assert!(is_lan_enabled_host("::"));
        assert!(is_lan_enabled_host("192.168.1.50"));
    }

    #[test]
    fn test_set_configured_host_in_db_preserves_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let db = SqliteStore::new(&dir.path().join("test.db")).unwrap();
        db.set_state("system_config", r#"{"server":{"port":9900}}"#)
            .unwrap();
        set_configured_host_in_db(&db, "0.0.0.0").unwrap();
        let raw = db.get_state("system_config").unwrap().unwrap();
        let val: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(val["server"]["host"], "0.0.0.0");
        assert_eq!(val["server"]["port"], 9900);
    }
}
