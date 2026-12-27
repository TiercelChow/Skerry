use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use skerry::config::AppConfig;
use skerry::daemon;
use skerry::error;
use skerry::infra::sqlite_store::SqliteStore;
use skerry::paths;
use skerry::startup_migration;
use skerry::timeline_migration::migrate_timeline_images;
use skerry::BRAND_SLOGAN;

// ── CLI ───────────────────────────────────────────────────────────────

#[derive(clap::Parser)]
#[command(
    name = "skerry",
    version,
    about = "Your private sanctuary of clarity. — Local knowledge engine, reader, timeline and LLM Wiki"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Command>,

    /// Optional path to a custom TOML configuration file.
    #[arg(long, global = true)]
    config: Option<std::path::PathBuf>,

    /// Override the bind host (used when no subcommand is given).
    #[arg(long, global = true)]
    host: Option<String>,

    /// Override the bind port (used when no subcommand is given).
    #[arg(long, global = true)]
    port: Option<u16>,
}

#[derive(clap::Subcommand)]
enum Command {
    /// Start the server (background by default).
    Start {
        #[arg(long)]
        host: Option<String>,
        #[arg(long)]
        port: Option<u16>,
        /// Run in the foreground (don't daemonize).
        #[arg(long)]
        foreground: bool,
    },
    /// Restart the running server.
    Restart {
        #[arg(long)]
        host: Option<String>,
        #[arg(long)]
        port: Option<u16>,
        /// Run in the foreground after stopping.
        #[arg(long)]
        foreground: bool,
    },
    /// Stop the running server.
    Stop,
    /// Show server status.
    Status,
    /// View or modify configuration.
    Config {
        #[command(subcommand)]
        action: ConfigCmd,
    },
    /// Print version information.
    Version,
    /// Import an old installation once, without starting the server.
    MigrateData {
        #[arg(long)]
        source: std::path::PathBuf,
        #[arg(long)]
        target: Option<std::path::PathBuf>,
    },
    /// Copy referenced legacy Timeline photos once; never starts the server.
    MigrateTimelineImages {
        #[arg(long)]
        database: std::path::PathBuf,
        #[arg(long)]
        source: std::path::PathBuf,
    },
}

#[derive(clap::Subcommand)]
enum ConfigCmd {
    /// Show all configuration.
    Show,
    /// Get a specific config value.
    Get { key: String },
    /// Set a config value (persisted to the database).
    Set { key: String, value: String },
}

fn needs_startup_preparation(command: &Option<Command>) -> bool {
    matches!(
        command,
        None | Some(Command::Start { .. })
            | Some(Command::Restart { .. })
            | Some(Command::Config { .. })
    )
}

fn main() {
    let cli = <Cli as clap::Parser>::parse();

    if needs_startup_preparation(&cli.cmd) {
        let preparation = AppConfig::load_with_path(cli.config.as_deref())
            .and_then(|config| startup_migration::prepare_startup(&config));
        match preparation {
            Ok(Some(report)) => eprintln!(
                "数据已迁移至 {}（{} 个文件）；原数据归档于 {}",
                report.target.display(),
                report.copied_files,
                report.archive.display()
            ),
            Ok(None) => {}
            Err(error) => {
                eprintln!("数据升级未完成：{error}");
                std::process::exit(1);
            }
        }
    }
    match cli.cmd {
        None => {
            init_logging();
            run_server(cli.config, cli.host, cli.port);
        }
        Some(Command::Start {
            host,
            port,
            foreground,
        }) => {
            start_command(cli.config, host, port, foreground);
        }
        Some(Command::Restart {
            host,
            port,
            foreground,
        }) => {
            match daemon::stop() {
                Ok(()) => println!("Stopped existing Skerry instance."),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    eprintln!("Failed to stop existing instance: {e}");
                    std::process::exit(1);
                }
            }
            start_command(cli.config, host, port, foreground);
        }
        Some(Command::Stop) => match daemon::stop() {
            Ok(()) => println!("Skerry stopped."),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                println!("Skerry is not running.");
            }
            Err(e) => {
                eprintln!("Failed to stop: {e}");
                std::process::exit(1);
            }
        },
        Some(Command::Status) => {
            show_status(cli.config.as_deref());
        }
        Some(Command::Config { action }) => {
            config_command(action, cli.config.as_deref());
        }
        Some(Command::Version) => {
            println!("skerry {} — {}", env!("CARGO_PKG_VERSION"), BRAND_SLOGAN);
            println!("Data directory: {}", paths::data_dir().display());
        }
        Some(Command::MigrateData { source, target }) => {
            let target = target.unwrap_or_else(paths::data_dir);
            match startup_migration::migrate(&source, &target) {
                Ok(report) => println!(
                    "{}",
                    serde_json::json!({"source":report.source,"target":report.target,"archive":report.archive,"copied_files":report.copied_files,"copied_bytes":report.copied_bytes,"records":report.records})
                ),
                Err(error) => {
                    eprintln!("数据迁移失败：{error}");
                    std::process::exit(1);
                }
            }
        }
        Some(Command::MigrateTimelineImages { database, source }) => {
            init_logging();
            let result = tokio::runtime::Runtime::new()
                .map_err(error::SkerryError::from)
                .and_then(|runtime| runtime.block_on(migrate_timeline_images(&database, &source)));
            match result.and_then(|report| {
                serde_json::to_string_pretty(&report).map_err(|error| {
                    error::SkerryError::Internal(format!("迁移报告序列化失败: {error}"))
                })
            }) {
                Ok(report) => println!("{report}"),
                Err(error) => {
                    eprintln!("图片迁移失败: {error}");
                    std::process::exit(1);
                }
            }
        }
    }
}

fn start_command(
    config_path: Option<std::path::PathBuf>,
    host: Option<String>,
    port: Option<u16>,
    foreground: bool,
) {
    if foreground {
        init_logging();
        run_server(config_path, host, port);
        return;
    }
    if daemon::is_running() {
        eprintln!("Skerry is already running (PID: {:?})", daemon::read_pid());
        std::process::exit(1);
    }
    let bind_port =
        port.unwrap_or_else(|| skerry::resolve_configured_port_with_config(config_path.as_deref()));
    if let Some(message) = daemon::port_conflict_message(bind_port) {
        eprintln!("{message}");
        std::process::exit(1);
    }
    match daemon::daemonize() {
        Ok(0) => {
            init_logging();
            run_server(config_path, host, port);
        }
        Ok(child_pid) => {
            println!("Skerry started (PID: {child_pid})");
            println!("Log: {}", paths::log_file().display());
        }
        Err(e) => {
            eprintln!("Failed to start daemon: {e}");
            std::process::exit(1);
        }
    }
}

fn init_logging() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "skerry=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();
}

fn run_server(
    config_path: Option<std::path::PathBuf>,
    host_override: Option<String>,
    port_override: Option<u16>,
) {
    let rt = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("Failed to create Tokio runtime: {e}");
            std::process::exit(1);
        }
    };
    rt.block_on(async {
        if let Err(e) =
            skerry::run_server_with_config(config_path, host_override, port_override, None, None)
                .await
        {
            tracing::error!("Fatal error: {e}");
            daemon::remove_own_pid();
            std::process::exit(1);
        }
    });
}

// ── CLI subcommand implementations ────────────────────────────────────

fn show_status(config_path: Option<&std::path::Path>) {
    match daemon::read_pid() {
        Some(pid) if daemon::is_process_running(pid) => {
            println!("Skerry is running (PID: {pid})");
            let port = skerry::resolve_configured_port_with_config(config_path);

            let health = tokio::runtime::Runtime::new().ok().and_then(|rt| {
                rt.block_on(async {
                    match reqwest::get(format!("http://127.0.0.1:{port}/v1/health")).await {
                        Ok(r) => r.json::<serde_json::Value>().await.ok(),
                        Err(_) => None,
                    }
                })
            });

            if let Some(h) = &health {
                if let Some(status) = h.get("status").and_then(|v| v.as_str()) {
                    println!("  Status: {status}");
                }
                if let Some(tools) = h.get("tools_count").and_then(|v| v.as_u64()) {
                    println!("  Tools: {tools}");
                }
                if let Some(uptime) = h.get("uptime_seconds").and_then(|v| v.as_u64()) {
                    println!("  Uptime: {}s", uptime);
                }
                if let Some(vault) = h.get("storage").and_then(|v| v.as_object()) {
                    if let Some(path) = vault.get("path").and_then(|v| v.as_str()) {
                        println!("  Data: {path}");
                    }
                }
            } else {
                println!("  (health endpoint unreachable — server may still be starting)");
            }
        }
        Some(_) => {
            println!("Skerry is not running (stale PID file found).");
            daemon::remove_pid();
        }
        None => {
            println!("Skerry is not running.");
        }
    }
    println!("  Data dir: {}", paths::data_dir().display());
}

fn config_command(action: ConfigCmd, config_path: Option<&std::path::Path>) {
    let db_path = match AppConfig::load_with_path(config_path) {
        Ok(config) => config.storage.db_path,
        Err(error) => {
            eprintln!("配置读取失败：{error}");
            std::process::exit(1)
        }
    };
    let db = match SqliteStore::new(&db_path) {
        Ok(db) => db,
        Err(e) => {
            eprintln!("Failed to open database at {}: {e}", db_path.display());
            std::process::exit(1);
        }
    };

    match action {
        ConfigCmd::Show => match db.get_state("system_config") {
            Ok(Some(json)) => {
                let parsed: serde_json::Value =
                    serde_json::from_str(&json).unwrap_or(serde_json::Value::String(json));
                println!(
                    "{}",
                    serde_json::to_string_pretty(&parsed).unwrap_or_default()
                );
            }
            _ => println!("No saved configuration. Using defaults + config/default.toml."),
        },
        ConfigCmd::Get { key } => match db.get_state("system_config") {
            Ok(Some(json)) => {
                let parsed: serde_json::Value =
                    serde_json::from_str(&json).unwrap_or(serde_json::Value::Null);
                let parts: Vec<&str> = key.split('.').collect();
                let mut current = &parsed;
                for part in &parts {
                    current = current.get(part).unwrap_or(&serde_json::Value::Null);
                }
                println!("{key} = {}", current);
            }
            _ => println!("No saved configuration."),
        },
        ConfigCmd::Set { key, value } => {
            let mut config: serde_json::Value = match db.get_state("system_config") {
                Ok(Some(json)) => serde_json::from_str(&json).unwrap_or(serde_json::json!({})),
                _ => serde_json::json!({}),
            };

            let parsed_value: serde_json::Value =
                serde_json::from_str(&value).unwrap_or(serde_json::Value::String(value.clone()));

            let parts: Vec<&str> = key.split('.').collect();
            let mut current = &mut config;
            for (i, part) in parts.iter().enumerate() {
                if i == parts.len() - 1 {
                    current[part] = parsed_value.clone();
                } else {
                    if !current[part].is_object() {
                        current[part] = serde_json::json!({});
                    }
                    current = &mut current[part];
                }
            }

            let json_str = serde_json::to_string(&config).unwrap_or_default();
            match db.set_state("system_config", &json_str) {
                Ok(()) => println!("Config updated: {key} = {value}"),
                Err(e) => eprintln!("Failed to save config: {e}"),
            }
        }
    }
}

#[cfg(test)]
mod cli_tests {
    use super::*;
    use clap::Parser;
    use skerry::infra::timeline_images::TimelineImages;
    use std::sync::Arc;

    #[test]
    fn test_upgrade_prepares_only_commands_that_can_open_a_database() {
        for args in [
            vec!["skerry"],
            vec!["skerry", "start"],
            vec!["skerry", "start", "--foreground"],
            vec!["skerry", "restart"],
            vec!["skerry", "--config", "/tmp/custom.toml", "start"],
            vec!["skerry", "config", "show"],
        ] {
            let cli = Cli::try_parse_from(args).unwrap();
            assert!(needs_startup_preparation(&cli.cmd));
        }
        let custom_cli = Cli::try_parse_from([
            "skerry",
            "--config",
            "/tmp/custom.toml",
            "restart",
            "--port",
            "9988",
        ])
        .unwrap();
        assert_eq!(
            custom_cli.config.as_deref(),
            Some(std::path::Path::new("/tmp/custom.toml"))
        );
        assert!(matches!(
            custom_cli.cmd,
            Some(Command::Restart {
                port: Some(9988),
                foreground: false,
                ..
            })
        ));
        for args in [
            vec!["skerry", "version"],
            vec!["skerry", "status"],
            vec!["skerry", "stop"],
            vec!["skerry", "migrate-data", "--source", "/old"],
        ] {
            let cli = Cli::try_parse_from(args).unwrap();
            assert!(!needs_startup_preparation(&cli.cmd));
        }
        assert!(Cli::try_parse_from(["skerry", "migrate-data"]).is_err());
        let cli = Cli::try_parse_from([
            "skerry",
            "migrate-data",
            "--source",
            "/old",
            "--target",
            "/new",
        ])
        .unwrap();
        assert!(
            matches!(cli.cmd,Some(Command::MigrateData{source,target:Some(target)}) if source==std::path::Path::new("/old")&&target==std::path::Path::new("/new"))
        );
    }

    #[test]
    fn test_manual_image_migration_requires_explicit_database_and_source() {
        assert!(Cli::try_parse_from(["skerry", "migrate-timeline-images"]).is_err());
        assert!(Cli::try_parse_from([
            "skerry",
            "migrate-timeline-images",
            "--database",
            "/tmp/skerry.db"
        ])
        .is_err());
        let cli = Cli::try_parse_from([
            "skerry",
            "migrate-timeline-images",
            "--database",
            "/tmp/skerry.db",
            "--source",
            "/tmp/old vault",
        ])
        .unwrap();
        assert!(
            matches!(cli.cmd, Some(Command::MigrateTimelineImages { database, source })
            if database == std::path::Path::new("/tmp/skerry.db")
                && source == std::path::Path::new("/tmp/old vault"))
        );
    }

    #[tokio::test]
    async fn test_manual_image_migration_copies_without_changing_memos_or_old_files() {
        let temp = tempfile::tempdir().unwrap();
        let database = temp.path().join("skerry.db");
        let source = temp.path().join("old vault");
        std::fs::create_dir_all(source.join("Timeline/images")).unwrap();
        let mut image = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(2, 2)
            .write_to(&mut image, image::ImageFormat::Png)
            .unwrap();
        let bytes = image.into_inner();
        let path = "Timeline/images/example.png";
        std::fs::write(source.join(path), &bytes).unwrap();
        let db = SqliteStore::new(&database).unwrap();
        db.with_connection(|conn| {
            conn.execute("INSERT INTO memos(id,timestamp,date,content,images,tags,file_path) VALUES('old','2026-10-01T00:00:00Z','2026-10-01','original',?1,'[]','old.md')", [format!("[\"{path}\"]")])?;
            Ok(())
        }).unwrap();
        let report = migrate_timeline_images(&database, &source).await.unwrap();
        assert_eq!(report.copied, 1);
        assert!(report.missing.is_empty());
        assert!(report.backup.is_file());
        assert_eq!(std::fs::read(source.join(path)).unwrap(), bytes);
        let images = TimelineImages::new(Arc::new(db), paths::timeline_dir(&database), 0).unwrap();
        assert_eq!(images.original(path).await.unwrap().0, bytes);
        let snapshot = rusqlite::Connection::open(report.backup).unwrap();
        let before: String = snapshot
            .query_row(
                "SELECT content || images || timestamp FROM memos WHERE id='old'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let after: String = rusqlite::Connection::open(&database)
            .unwrap()
            .query_row(
                "SELECT content || images || timestamp FROM memos WHERE id='old'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(before, after);
        assert_eq!(
            migrate_timeline_images(&database, &source)
                .await
                .unwrap()
                .copied,
            0
        );
    }

    #[tokio::test]
    async fn test_manual_image_migration_rejects_missing_inputs_without_creating_database() {
        let temp = tempfile::tempdir().unwrap();
        let database = temp.path().join("missing.db");
        assert!(migrate_timeline_images(&database, temp.path())
            .await
            .is_err());
        assert!(!database.exists());
        let database = temp.path().join("skerry.db");
        let _db = SqliteStore::new(&database).unwrap();
        assert!(
            migrate_timeline_images(&database, &temp.path().join("missing"))
                .await
                .is_err()
        );
        assert!(!temp.path().join("timeline").exists());
    }
}
