#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

//! Skerry Desktop — lightweight cross-platform menu-bar / system-tray host.
//!
//! Starts the embedded Skerry HTTP server in-process with no browser window,
//! placing a clean one-click icon in the macOS menu bar (top-right) or Windows
//! notification area (bottom-right).

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use tao::event::Event;
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tokio::sync::oneshot;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use skerry::config::AppConfig;
use skerry::{paths, startup_migration};

const MANUAL_URL: &str = "https://tiercelchow.github.io/Skerry/manual/";

#[cfg(target_os = "macos")]
const TRAY_TEMPLATE_PNG_BYTES: &[u8] = include_bytes!("../../../packaging/tray-template.png");
#[cfg(not(target_os = "macos"))]
const ICON_PNG_BYTES: &[u8] = include_bytes!("../../../frontend/public/skerry-icon-64.png");

#[derive(Debug)]
enum UserEvent {
    ServerReady(SocketAddr),
    ServerError(String),
    Menu(MenuEvent),
}

struct ServerHandle {
    shutdown_tx: Option<oneshot::Sender<()>>,
    join: Option<JoinHandle<()>>,
}

impl ServerHandle {
    fn stop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

struct ServerController {
    handle: Mutex<Option<ServerHandle>>,
    proxy: EventLoopProxy<UserEvent>,
}

impl ServerController {
    fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self {
            handle: Mutex::new(None),
            proxy,
        }
    }

    fn start(&self) {
        self.stop();
        let (ready_tx, ready_rx) = oneshot::channel::<SocketAddr>();
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let proxy_ready = self.proxy.clone();
        let proxy_err = self.proxy.clone();

        std::thread::spawn(move || {
            if let Ok(addr) = ready_rx.blocking_recv() {
                let _ = proxy_ready.send_event(UserEvent::ServerReady(addr));
            }
        });

        let join = std::thread::spawn(move || {
            let rt = match tokio::runtime::Runtime::new() {
                Ok(rt) => rt,
                Err(err) => {
                    let _ = proxy_err
                        .send_event(UserEvent::ServerError(format!("运行时初始化失败: {err}")));
                    return;
                }
            };
            rt.block_on(async move {
                if let Err(err) =
                    skerry::run_server_managed(None, None, Some(ready_tx), Some(shutdown_rx)).await
                {
                    tracing::error!("Skerry desktop server exited with error: {err}");
                    let _ = proxy_err.send_event(UserEvent::ServerError(err.to_string()));
                }
            });
        });

        if let Ok(mut guard) = self.handle.lock() {
            *guard = Some(ServerHandle {
                shutdown_tx: Some(shutdown_tx),
                join: Some(join),
            });
        }
    }

    fn stop(&self) {
        if let Ok(mut guard) = self.handle.lock() {
            if let Some(mut handle) = guard.take() {
                handle.stop();
            }
        }
    }
}

fn init_file_logging() {
    let dir = paths::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let log_path = paths::log_file();
    skerry::rotate_log_if_needed(&log_path, skerry::DEFAULT_MAX_LOG_BYTES);
    if let Ok(file) = OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = tracing_subscriber::registry()
            .with(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| "skerry=info,tower_http=info".into()),
            )
            .with(
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .with_writer(Mutex::new(file)),
            )
            .try_init();
    }
}

fn detect_lan_ipv4() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_unspecified() => Some(v4.to_string()),
        _ => None,
    }
}

/// Probe `127.0.0.1:<port>/v1/health` to verify an active Skerry instance (and avoid
/// confusing another unrelated service listening on the same port for Skerry).
fn is_skerry_responding(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    let req =
        format!("GET /v1/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut buf = [0u8; 2048];
    let Ok(n) = stream.read(&mut buf) else {
        return false;
    };
    let body = String::from_utf8_lossy(&buf[..n]);
    body.contains("\"status\":\"ok\"") && body.contains("\"tools_count\"")
}

fn summarize_server_error(err: &str, port: u16) -> String {
    let lower = err.to_ascii_lowercase();
    if lower.contains("address already in use")
        || lower.contains("绑定地址")
        || lower.contains("10048")
    {
        return format!("✕ 端口 {port} 已被占用（请查看日志）");
    }
    "✕ 启动失败（请查看运行日志）".to_string()
}

fn format_lan_menu_label(lan_enabled: bool, lan_ip: Option<&str>, port: u16) -> String {
    if !lan_enabled {
        return "复制局域网地址（需先开启局域网访问）".to_string();
    }
    match lan_ip {
        Some(ip) => format!("复制局域网地址 ({ip}:{port})"),
        None => format!("复制局域网地址 (未检测到局域网 IP · :{port})"),
    }
}

#[cfg(target_os = "macos")]
fn build_tray_icon() -> Icon {
    let img = image::load_from_memory(TRAY_TEMPLATE_PNG_BYTES)
        .expect("embedded skerry macOS template icon PNG must decode")
        .to_rgba8();
    let (width, height) = img.dimensions();
    Icon::from_rgba(img.into_raw(), width, height).expect("valid macOS template tray icon")
}

#[cfg(not(target_os = "macos"))]
fn build_tray_icon() -> Icon {
    use image::imageops::FilterType;
    // 64x64 downscales crisply across 100%-200% Windows HiDPI taskbars instead of upscaling 32px.
    let target_size: u32 = 64;
    let img = image::load_from_memory(ICON_PNG_BYTES)
        .expect("embedded skerry icon PNG must decode")
        .resize_exact(target_size, target_size, FilterType::Lanczos3)
        .to_rgba8();

    // Apply a smooth rounded-square alpha mask for Windows/Linux tray icons.
    let mut rgba = img.into_raw();
    let s = target_size as f32;
    let radius = s * 0.22;
    let inset = (s / 32.0).max(1.0);
    let min_c = inset;
    let max_c = s - inset;

    for y in 0..target_size {
        for x in 0..target_size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let dx = (min_c + radius - px).max(px - (max_c - radius)).max(0.0);
            let dy = (min_c + radius - py).max(py - (max_c - radius)).max(0.0);
            let dist = (dx * dx + dy * dy).sqrt() - radius;
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            let idx = ((y * target_size + x) * 4 + 3) as usize;
            rgba[idx] = (rgba[idx] as f32 * cov).round() as u8;
        }
    }

    Icon::from_rgba(rgba, target_size, target_size).expect("valid RGBA tray icon")
}

fn copy_to_clipboard(text: &str) {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let _ = cb.set_text(text.to_string());
    }
}

fn open_path(path: &std::path::Path) {
    let _ = open::that(path);
}

// ── Launch at Login (macOS / Windows / Linux) ─────────────────────────

#[cfg(target_os = "macos")]
mod autostart {
    use std::path::PathBuf;

    fn plist_path() -> Option<PathBuf> {
        let home = std::env::var("HOME").ok()?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("LaunchAgents")
                .join("com.skerry.desktop.plist"),
        )
    }

    pub fn is_enabled() -> bool {
        plist_path().is_some_and(|p| p.exists())
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        let path = plist_path().ok_or_else(|| "无法定位 LaunchAgents 目录".to_string())?;
        if !enable {
            if path.exists() {
                std::fs::remove_file(&path).map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let escaped = exe
            .to_string_lossy()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>com.skerry.desktop</string>
  <key>ProgramArguments</key>
  <array>
    <string>{escaped}</string>
    <string>--background</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#
        );
        std::fs::write(&path, plist).map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "windows")]
mod autostart {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x08000000;
    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "Skerry";

    pub fn is_enabled() -> bool {
        Command::new("reg")
            .args(["query", RUN_KEY, "/v", VALUE_NAME])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|o| o.status.success())
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        if !enable {
            let _ = Command::new("reg")
                .args(["delete", RUN_KEY, "/v", VALUE_NAME, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let quoted = format!("\"{}\" --background", exe.display());
        let output = Command::new("reg")
            .args([
                "add", RUN_KEY, "/v", VALUE_NAME, "/t", "REG_SZ", "/d", &quoted, "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod autostart {
    use std::path::PathBuf;

    fn desktop_entry_path() -> Option<PathBuf> {
        let base = std::env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".config")))
            .ok()?;
        Some(base.join("autostart").join("skerry.desktop"))
    }

    pub fn is_enabled() -> bool {
        desktop_entry_path().is_some_and(|p| p.exists())
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        let path = desktop_entry_path().ok_or_else(|| "无法定位 autostart 目录".to_string())?;
        if !enable {
            if path.exists() {
                std::fs::remove_file(&path).map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let content = format!(
            "[Desktop Entry]\nType=Application\nName=Skerry\nExec=\"{}\" --background\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        std::fs::write(&path, content).map_err(|e| e.to_string())
    }
}

// ── Main Entrypoint ───────────────────────────────────────────────────

fn main() {
    init_file_logging();

    let start_in_background =
        std::env::args().any(|arg| arg == "--background" || arg == "--autostart");

    // Prepare/migrate data directory once before boot.
    if let Err(err) = AppConfig::load().and_then(|c| startup_migration::prepare_startup(&c)) {
        tracing::error!("启动准备失败: {err}");
    }

    let initial_port = skerry::resolve_configured_port();

    // Single-instance behavior: if Skerry is already serving on the configured port,
    // double-clicking the app icon simply opens Skerry in the default browser.
    if is_skerry_responding(initial_port) {
        let url = format!("http://127.0.0.1:{initial_port}");
        tracing::info!("检测到 Skerry 已在运行，直接打开 {url}");
        if !start_in_background {
            let _ = open::that(&url);
        }
        return;
    }

    let initial_lan = skerry::is_lan_enabled_host(&skerry::resolve_configured_host());

    #[cfg(target_os = "macos")]
    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(not(target_os = "macos"))]
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();

    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }

    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(move |event| {
        let _ = proxy.send_event(UserEvent::Menu(event));
    }));

    // Build native tray menu
    let status_item = MenuItem::with_id(
        MenuId::new("status"),
        format!("○ 正在启动 · 127.0.0.1:{initial_port}"),
        false,
        None,
    );
    let open_item = MenuItem::with_id(MenuId::new("open"), "打开 Skerry", true, None);
    let copy_local_item = MenuItem::with_id(
        MenuId::new("copy_local"),
        format!("复制本地地址 (127.0.0.1:{initial_port})"),
        true,
        None,
    );
    let lan_ip = detect_lan_ipv4();
    let copy_lan_item = MenuItem::with_id(
        MenuId::new("copy_lan"),
        format_lan_menu_label(initial_lan, lan_ip.as_deref(), initial_port),
        initial_lan && lan_ip.is_some(),
        None,
    );
    let lan_access_item = CheckMenuItem::with_id(
        MenuId::new("lan_access"),
        "允许局域网访问（手机/平板）",
        true,
        initial_lan,
        None,
    );
    let restart_item = MenuItem::with_id(MenuId::new("restart"), "重启服务", true, None);
    let autostart_item = CheckMenuItem::with_id(
        MenuId::new("autostart"),
        "开机自启动",
        true,
        autostart::is_enabled(),
        None,
    );
    let open_data_item = MenuItem::with_id(MenuId::new("open_data"), "打开数据目录", true, None);
    let open_log_item = MenuItem::with_id(MenuId::new("open_log"), "查看运行日志", true, None);
    let manual_item = MenuItem::with_id(MenuId::new("manual"), "使用手册", true, None);
    let about_item = MenuItem::with_id(
        MenuId::new("about"),
        format!("关于 Skerry (v{})", env!("CARGO_PKG_VERSION")),
        true,
        None,
    );
    let quit_item = MenuItem::with_id(MenuId::new("quit"), "退出 Skerry", true, None);

    let menu = Menu::new();
    let _ = menu.append(&status_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&open_item);
    let _ = menu.append(&copy_local_item);
    let _ = menu.append(&copy_lan_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&lan_access_item);
    let _ = menu.append(&restart_item);
    let _ = menu.append(&autostart_item);
    let _ = menu.append(&open_data_item);
    let _ = menu.append(&open_log_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&manual_item);
    let _ = menu.append(&about_item);
    let _ = menu.append(&quit_item);

    let mut tray_icon: Option<TrayIcon> = None;
    let controller = Arc::new(ServerController::new(event_loop.create_proxy()));
    let active_port = Arc::new(Mutex::new(initial_port));
    let mut opened_on_first_ready = start_in_background;

    // Launch embedded server immediately.
    controller.start();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::NewEvents(tao::event::StartCause::Init) => {
                let icon = build_tray_icon();
                let builder = TrayIconBuilder::new()
                    .with_menu(Box::new(menu.clone()))
                    .with_tooltip(format!("Skerry · 127.0.0.1:{initial_port}"))
                    .with_icon(icon)
                    .with_menu_on_left_click(true);
                #[cfg(target_os = "macos")]
                let builder = builder.with_icon_as_template(true);
                match builder.build() {
                    Ok(tray) => {
                        tray_icon = Some(tray);
                    }
                    Err(err) => {
                        tracing::error!("创建托盘图标失败: {err}");
                    }
                }
            }
            Event::UserEvent(UserEvent::ServerReady(addr)) => {
                let port = addr.port();
                let lan_active = addr.ip().is_unspecified() || !addr.ip().is_loopback();
                if let Ok(mut p) = active_port.lock() {
                    *p = port;
                }
                let current_lan_ip = detect_lan_ipv4().or_else(|| lan_ip.clone());
                status_item.set_text(if lan_active {
                    format!("● 运行中 · 局域网 :{port}")
                } else {
                    format!("● 运行中 · 仅本机 127.0.0.1:{port}")
                });
                copy_local_item.set_text(format!("复制本地地址 (127.0.0.1:{port})"));
                copy_lan_item.set_text(format_lan_menu_label(
                    lan_active,
                    current_lan_ip.as_deref(),
                    port,
                ));
                copy_lan_item.set_enabled(lan_active && current_lan_ip.is_some());
                lan_access_item.set_checked(lan_active);
                if let Some(ref tray) = tray_icon {
                    let _ =
                        tray.set_tooltip(Some(format!("Skerry 运行中 · http://127.0.0.1:{port}")));
                }
                if !opened_on_first_ready {
                    opened_on_first_ready = true;
                    let _ = open::that(format!("http://127.0.0.1:{port}"));
                }
            }
            Event::UserEvent(UserEvent::ServerError(err)) => {
                let port = *active_port.lock().unwrap_or_else(|e| e.into_inner());
                tracing::error!("服务异常: {err}");
                status_item.set_text(summarize_server_error(&err, port));
                if let Some(ref tray) = tray_icon {
                    let _ = tray.set_tooltip(Some("Skerry 启动失败"));
                }
            }
            Event::UserEvent(UserEvent::Menu(menu_event)) => {
                let id = menu_event.id().0.as_str();
                let port = *active_port.lock().unwrap_or_else(|e| e.into_inner());
                match id {
                    "open" => {
                        let _ = open::that(format!("http://127.0.0.1:{port}"));
                    }
                    "copy_local" => {
                        copy_to_clipboard(&format!("http://127.0.0.1:{port}"));
                    }
                    "copy_lan" => {
                        if let Some(ip) = detect_lan_ipv4().or_else(|| lan_ip.clone()) {
                            copy_to_clipboard(&format!("http://{ip}:{port}"));
                        }
                    }
                    "lan_access" => {
                        let desired = lan_access_item.is_checked();
                        let target_host = if desired { "0.0.0.0" } else { "127.0.0.1" };
                        match skerry::set_configured_host(target_host) {
                            Ok(()) => {
                                status_item.set_text(if desired {
                                    "○ 正在切换为局域网可访问…"
                                } else {
                                    "○ 正在切换为仅本机访问…"
                                });
                                controller.start();
                            }
                            Err(err) => {
                                tracing::error!("切换局域网访问配置失败: {err}");
                                lan_access_item.set_checked(!desired);
                            }
                        }
                    }
                    "restart" => {
                        status_item.set_text("○ 正在重启…");
                        controller.start();
                    }
                    "autostart" => {
                        let desired = autostart_item.is_checked();
                        if let Err(err) = autostart::set_enabled(desired) {
                            tracing::error!("更新开机自启动失败: {err}");
                            autostart_item.set_checked(!desired);
                        }
                    }
                    "open_data" => {
                        let dir = paths::data_dir();
                        let _ = std::fs::create_dir_all(&dir);
                        open_path(&dir);
                    }
                    "open_log" => {
                        let log = paths::log_file();
                        if !log.exists() {
                            let _ = OpenOptions::new().create(true).append(true).open(&log);
                        }
                        open_path(&log);
                    }
                    "manual" => {
                        let _ = open::that(MANUAL_URL);
                    }
                    "about" => {
                        let _ = open::that(format!("http://127.0.0.1:{port}/?about=1"));
                    }
                    "quit" => {
                        status_item.set_text("○ 正在关闭…");
                        controller.stop();
                        tray_icon.take();
                        *control_flow = ControlFlow::Exit;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    });
}
