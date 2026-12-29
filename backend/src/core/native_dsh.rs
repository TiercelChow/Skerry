//! Connection and transport for the native dsh Web application. No Agent/session API lives here.
use std::collections::BTreeMap;
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::{CONNECTION, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE, UPGRADE};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use hyper::body::Body as HttpBody;
use hyper_util::rt::TokioIo;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::SkerryError;

pub const DSH_PACKAGE: &str = "@deepseek-ai/dsh@0.2.2-rc.5";
const DSH_VERSION: &str = "0.2.2-rc.5";
const MIN_NODE_VERSION: (u64, u64, u64) = (24, 9, 0);

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConnectionConfig {
    upstream_url: Option<String>,
    login_token: Option<String>,
    managed: bool,
    launcher_pid: Option<u32>,
    #[serde(default)]
    startup_log: Option<String>,
    #[serde(default)]
    stderr_log: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DshConnectionState {
    Unconfigured,
    Starting,
    Unreachable,
    AuthRequired,
    Unavailable,
    Ready,
}

#[derive(Clone, Debug, Serialize)]
pub struct DshStatus {
    pub configured: bool,
    pub connected: bool,
    pub reachable: bool,
    pub connection_state: DshConnectionState,
    pub http_status: Option<u16>,
    pub upstream_url: Option<String>,
    pub iframe_url: &'static str,
    pub managed: bool,
    pub message: Option<String>,
    pub version: Option<&'static str>,
    pub skills_directory: PathBuf,
    pub workspace_directory: Option<PathBuf>,
    pub mcp_url: String,
}

pub struct NativeDsh {
    directory: PathBuf,
    config: Mutex<ConnectionConfig>,
    launch_lock: tokio::sync::Mutex<()>,
    client: reqwest::Client,
}

fn invalid(message: &str) -> SkerryError {
    SkerryError::KnowledgeValidation(message.into())
}

fn private_directory(path: &Path) -> Result<(), SkerryError> {
    if let Ok(metadata) = std::fs::symlink_metadata(path) {
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(invalid("dsh 管理目录必须是普通本地目录"));
        }
    }
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn private_write(path: &Path, bytes: &[u8]) -> Result<(), SkerryError> {
    let parent = path.parent().ok_or_else(|| invalid("本地配置目录无效"))?;
    private_directory(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn parse_native_url(input: &str) -> Result<(reqwest::Url, Option<String>), SkerryError> {
    let mut url = reqwest::Url::parse(input.trim())
        .map_err(|_| invalid("请输入 dsh Web 的本机 HTTP(S) 地址"))?;
    let loopback = match url.host_str() {
        Some("localhost") => true,
        Some(host) => host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback()),
        None => false,
    };
    if !loopback
        || !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
    {
        return Err(invalid("dsh 地址必须是本机回环 HTTP(S) 根地址，例如 http://127.0.0.1:3080/；请勿填写 Skerry 的 /dsh/ 代理地址"));
    }
    let mut token = None;
    for (name, value) in url.query_pairs() {
        if name != "token" || token.is_some() || value.is_empty() || value.len() > 4096 {
            return Err(invalid("dsh 登录链接只能包含一个有效 token"));
        }
        token = Some(value.into_owned());
    }
    url.set_query(None);
    url.set_fragment(None);
    Ok((url, token))
}

impl NativeDsh {
    pub fn new(data_dir: &Path) -> Result<Self, SkerryError> {
        let directory = data_dir.join("dsh");
        private_directory(&directory)?;
        if std::fs::symlink_metadata(directory.join("connection.json"))
            .is_ok_and(|meta| meta.file_type().is_symlink())
        {
            return Err(invalid("dsh 连接配置不能是符号链接"));
        }
        let config = match std::fs::read(directory.join("connection.json")) {
            Ok(bytes) => serde_json::from_slice::<ConnectionConfig>(&bytes)
                .map_err(|_| invalid("dsh 连接配置损坏，请重新设置连接；没有创建或修改会话"))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => ConnectionConfig::default(),
            Err(e) => return Err(e.into()),
        };
        if let Some(url) = &config.upstream_url {
            parse_native_url(url)?;
        }
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(4))
            .build()
            .map_err(|_| invalid("无法建立 dsh 本机连接客户端"))?;
        Ok(Self {
            directory,
            config: Mutex::new(config),
            launch_lock: tokio::sync::Mutex::new(()),
            client,
        })
    }

    // dsh resolves an existing absolute directory. Keep generated files separate
    // from credentials, Skills and the app database. An invalid directory must
    // disable the workbench only, never prevent Skerry itself from starting.
    fn workspace_directory(&self) -> Result<PathBuf, SkerryError> {
        let root = self
            .directory
            .parent()
            .unwrap_or(&self.directory)
            .join("workspaces");
        private_directory(&root)?;
        let workspace = root.join("Skerry");
        private_directory(&workspace)?;
        Ok(crate::paths::canonicalize_clean(&workspace)?)
    }

    fn connection(&self) -> Result<ConnectionConfig, SkerryError> {
        self.config
            .lock()
            .map(|v| v.clone())
            .map_err(|_| invalid("dsh 连接配置暂不可用"))
    }

    fn persist(&self, value: ConnectionConfig) -> Result<(), SkerryError> {
        let mut config = self
            .config
            .lock()
            .map_err(|_| invalid("dsh 连接配置暂不可用"))?;
        private_write(
            &self.directory.join("connection.json"),
            &serde_json::to_vec_pretty(&value).map_err(|_| invalid("无法保存 dsh 连接配置"))?,
        )?;
        *config = value;
        Ok(())
    }

    pub fn save_connection(&self, input: &str) -> Result<(), SkerryError> {
        let _launch = self
            .launch_lock
            .try_lock()
            .map_err(|_| invalid("dsh 正在启动，请待启动结果返回后再修改连接"))?;
        let (url, login_token) = parse_native_url(input)?;
        self.persist(ConnectionConfig {
            upstream_url: Some(url.to_string()),
            login_token,
            managed: false,
            launcher_pid: None,
            startup_log: None,
            stderr_log: None,
        })
    }

    fn refresh_pending(&self) -> Result<ConnectionConfig, SkerryError> {
        let original = self.connection()?;
        if let Some(name) = original
            .startup_log
            .as_deref()
            .filter(|_| original.managed && original.login_token.is_none())
        {
            if Path::new(name).components().count() != 1
                || !name.starts_with("startup-")
                || !name.ends_with(".private.log")
            {
                return Err(invalid("dsh 启动记录路径无效"));
            }
            if let Ok(output) = std::fs::read_to_string(self.directory.join(name)) {
                if let Some(token) = readiness_token(&output) {
                    let mut current = self
                        .config
                        .lock()
                        .map_err(|_| invalid("dsh 连接配置暂不可用"))?;
                    if *current == original {
                        let mut ready = original.clone();
                        ready.login_token = Some(token);
                        ready.startup_log = None;
                        private_write(
                            &self.directory.join("connection.json"),
                            &serde_json::to_vec_pretty(&ready)
                                .map_err(|_| invalid("无法保存原生启动状态"))?,
                        )?;
                        *current = ready;
                    }
                }
            }
        }
        self.connection()
    }

    pub fn describe(&self, connected: bool) -> DshStatus {
        let config = self.connection().unwrap_or_default();
        DshStatus {
            configured: config.upstream_url.is_some(),
            connected,
            reachable: connected,
            connection_state: if connected {
                DshConnectionState::Ready
            } else if config.upstream_url.is_some() {
                DshConnectionState::Unreachable
            } else {
                DshConnectionState::Unconfigured
            },
            http_status: None,
            upstream_url: config.upstream_url,
            iframe_url: "/dsh/",
            managed: config.managed,
            message: if connected {
                None
            } else {
                Some("连接 dsh Web，或启动一个常驻原生实例；会话由 dsh 管理。".into())
            },
            version: config.managed.then_some(DSH_VERSION),
            workspace_directory: self.workspace_directory().ok(),
            skills_directory: crate::paths::strip_windows_verbatim(
                self.directory
                    .parent()
                    .unwrap_or(&self.directory)
                    .join("skills"),
            ),
            mcp_url: String::new(),
        }
    }

    /// Check the saved login using root GETs only. Never create or activate a Session.
    async fn probe_login(&self, config: &ConnectionConfig) -> (DshConnectionState, Option<u16>) {
        let Some(base) = &config.upstream_url else {
            return (DshConnectionState::Unconfigured, None);
        };
        let Ok(mut url) = reqwest::Url::parse(base) else {
            return (DshConnectionState::Unreachable, None);
        };
        if let Some(token) = &config.login_token {
            url.query_pairs_mut().append_pair("token", token);
        }
        let response =
            match tokio::time::timeout(Duration::from_secs(5), self.client.get(url).send()).await {
                Ok(Ok(response)) => response,
                _ => return (DshConnectionState::Unreachable, None),
            };
        let code = response.status();
        if code == StatusCode::OK {
            return (DshConnectionState::Ready, Some(code.as_u16()));
        }
        if matches!(code, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
            return (DshConnectionState::AuthRequired, Some(code.as_u16()));
        }
        // Native sign-in returns a redirect plus its browser cookie. Prove that
        // cookie works at the configured root; never follow an arbitrary Location.
        if matches!(code, StatusCode::FOUND | StatusCode::SEE_OTHER) {
            let cookies = response
                .headers()
                .get_all(SET_COOKIE)
                .iter()
                .filter_map(|value| value.to_str().ok())
                .filter_map(|value| value.split(';').next())
                .filter(|value| value.trim().starts_with("dsh-auth-"))
                .collect::<Vec<_>>()
                .join("; ");
            if !cookies.is_empty() {
                let follow = self.client.get(base).header(COOKIE, cookies);
                if let Ok(Ok(response)) =
                    tokio::time::timeout(Duration::from_secs(5), follow.send()).await
                {
                    let code = response.status();
                    return (
                        if code == StatusCode::OK {
                            DshConnectionState::Ready
                        } else if matches!(code, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
                            DshConnectionState::AuthRequired
                        } else {
                            DshConnectionState::Unavailable
                        },
                        Some(code.as_u16()),
                    );
                }
            }
        }
        (DshConnectionState::Unavailable, Some(code.as_u16()))
    }

    fn read_managed_stderr(&self, config: &ConnectionConfig) -> Option<String> {
        let name = config.stderr_log.as_deref().filter(|_| config.managed)?;
        if Path::new(name).components().count() != 1
            || !name.starts_with("startup-")
            || !name.ends_with(".private.stderr.log")
        {
            return None;
        }
        let path = self.directory.join(name);
        if std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return None;
        }
        let bytes = std::fs::read(&path).ok()?;
        let slice = if bytes.len() > 65_536 {
            &bytes[..65_536]
        } else {
            &bytes
        };
        Some(String::from_utf8_lossy(slice).into_owned())
    }

    pub async fn status(&self, server_port: u16) -> DshStatus {
        let config = self.refresh_pending().unwrap_or_default();
        let (mut state, http_status) = if config.managed && config.startup_log.is_some() {
            (DshConnectionState::Starting, None)
        } else {
            self.probe_login(&config).await
        };
        let startup_issue = if state == DshConnectionState::Ready && config.managed {
            self.read_managed_stderr(&config)
                .and_then(|stderr| diagnose_startup_stderr(&stderr))
        } else {
            None
        };
        if startup_issue.is_some() {
            state = DshConnectionState::Unavailable;
        }
        let connected = state == DshConnectionState::Ready;
        let mut status = self.describe(connected);
        status.connection_state = state;
        status.http_status = http_status;
        status.reachable = matches!(
            state,
            DshConnectionState::Ready
                | DshConnectionState::AuthRequired
                | DshConnectionState::Unavailable
        );
        status.message =
            match state {
                DshConnectionState::Ready => None,
                DshConnectionState::AuthRequired => Some(format!(
                "服务正在运行，但当前登录未通过（{}）；请在连接设置中重新填写有效的 dsh 登录链接。",
                http_status.unwrap_or(401)
            )),
                DshConnectionState::Starting => {
                    Some("原生 dsh 仍在启动，请稍后检查连接；不会重复启动或中止该实例。".into())
                }
                DshConnectionState::Unavailable => Some(startup_issue.unwrap_or_else(|| {
                    "服务有响应，但工作台登录入口不可用；请检查当前实例。".into()
                })),
                DshConnectionState::Unreachable => {
                    Some("无法连接 dsh 服务，请检查现有实例是否正在运行。".into())
                }
                DshConnectionState::Unconfigured => {
                    Some("尚未设置 dsh 连接，请填写实例地址或登录链接。".into())
                }
            };
        let imported = self.directory.join("model-import.done.json");
        if connected
            && !imported.exists()
            && self
                .directory
                .join("model-import.done.json.failed.json")
                .exists()
        {
            status.message = Some("dsh 连接可用，但旧模型配置尚未导入成功；原配置已保留，请在 dsh 原生模型设置中检查或重新配置。".into());
        } else if connected
            && !imported.exists()
            && self.directory.join("model-import.private.json").exists()
        {
            status.message =
                Some("原生 dsh 已启动，正在导入已有模型配置，请稍后刷新模型列表。".into());
        }
        status.mcp_url = format!("http://127.0.0.1:{server_port}/v1/mcp/knowledge");
        status
    }

    /// Start one persistent Web Host. stdout/stderr are files, so Skerry exit cannot break its pipes.
    pub async fn start(
        &self,
        server_port: u16,
        skills_root: &Path,
        mcp_url: &str,
        mcp_headers: &BTreeMap<String, String>,
        model_import_patch: Option<&Path>,
    ) -> Result<DshStatus, SkerryError> {
        let _launch = self.launch_lock.lock().await;
        self.start_locked(
            server_port,
            skills_root,
            mcp_url,
            mcp_headers,
            model_import_patch,
        )
        .await
    }

    /// Stop a Skerry-managed dsh instance (if running) and launch a fresh one.
    /// External user-managed instances are never terminated by Skerry.
    pub async fn restart(
        &self,
        server_port: u16,
        skills_root: &Path,
        mcp_url: &str,
        mcp_headers: &BTreeMap<String, String>,
        model_import_patch: Option<&Path>,
    ) -> Result<DshStatus, SkerryError> {
        let _launch = self.launch_lock.lock().await;
        let existing = self.connection()?;
        if existing.upstream_url.is_some() && !existing.managed {
            return Err(invalid(
                "当前配置的是外部 dsh 实例，请在外部自行重启或重新设置连接地址；不会另建替代会话",
            ));
        }
        if let Some(pid) = existing.launcher_pid.filter(|_| existing.managed) {
            let _ = tokio::task::spawn_blocking(move || {
                crate::daemon::terminate_process_tree(pid as i32);
            })
            .await;
        }
        self.persist(ConnectionConfig::default())?;
        self.start_locked(
            server_port,
            skills_root,
            mcp_url,
            mcp_headers,
            model_import_patch,
        )
        .await
    }

    async fn start_locked(
        &self,
        server_port: u16,
        skills_root: &Path,
        mcp_url: &str,
        mcp_headers: &BTreeMap<String, String>,
        model_import_patch: Option<&Path>,
    ) -> Result<DshStatus, SkerryError> {
        let current = self.status(server_port).await;
        if current.reachable {
            return Ok(current);
        }
        let pending = self.connection()?;
        if pending.managed
            && pending.startup_log.is_some()
            && pending
                .launcher_pid
                .is_some_and(|pid| crate::daemon::is_process_running(pid as i32))
        {
            return Ok(current);
        }
        if current.configured && !current.managed {
            return Err(invalid(
                "当前配置的是外部 dsh 实例，请先启动该实例或重新设置地址；不会另建替代会话",
            ));
        }
        check_local_node_runtime()?;
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|_| invalid("无法为 dsh 分配本机端口"))?;
        let managed_port = listener
            .local_addr()
            .map_err(|_| invalid("无法读取 dsh 本机端口"))?
            .port();
        drop(listener);
        let clean_skills_root = crate::paths::strip_windows_verbatim(skills_root.to_path_buf());
        // An additional host-level provider joins native preset catalogs without replacing their roots.
        let patch = self.directory.join("native.patch.json");
        let body = json!([{"insert":[
            {"id":"skerry-native-knowledge","name":"@deepseek-ai/dsh-mcp-client","config":{
                "serverName":"skerry","transport":"streamable-http","url":mcp_url,
                "headers":mcp_headers,"reconnect":{"enabled":true},"toolCallTimeoutMs":60000
            }},
            {"id":"skerry-native-skills","name":"@deepseek-ai/dsh-skill-filesystem","config":{
                "providerName":"skerry","includeDefaultRoots":false,"customSkillDirs":[clean_skills_root],"watch":true
            }}
        ]}]);
        private_write(
            &patch,
            &serde_json::to_vec_pretty(&body).map_err(|_| invalid("无法生成 dsh 知识服务配置"))?,
        )?;
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let startup_log_name = format!("startup-{nonce}.private.log");
        let stderr_log_name = format!("startup-{nonce}.private.stderr.log");
        let output = self.directory.join(&startup_log_name);
        let error_output = self.directory.join(&stderr_log_name);
        private_write(&output, b"")?;
        private_write(&error_output, b"")?;
        let log = std::fs::OpenOptions::new().append(true).open(&output)?;
        let error_log = std::fs::OpenOptions::new()
            .append(true)
            .open(&error_output)?;
        let mut command = std::process::Command::new(if cfg!(windows) { "npx.cmd" } else { "npx" });
        if let Ok(workspace) = self.workspace_directory() {
            command.current_dir(workspace);
        }
        // Launcher overlays must precede the Web application's passthrough flags.
        command
            .args(["-y", DSH_PACKAGE, "--profile", "web", "--patch"])
            .arg(&patch);
        if let Some(import) = model_import_patch {
            command.arg("--patch").arg(import);
        }
        command
            .args([
                "--no-open",
                "--host",
                "127.0.0.1",
                "--port",
                &managed_port.to_string(),
                "--public-url",
                &format!("http://127.0.0.1:{server_port}/dsh/"),
            ])
            .stdin(std::process::Stdio::null())
            .stdout(log)
            .stderr(error_log);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
            command.creation_flags(0x0800_0000 | 0x0000_0200);
        }
        let mut process = command.spawn().map_err(|_| {
            invalid("无法启动 dsh；请确认 Node.js (>= 24.9.0) 与 npx 已安装并可访问软件源")
        })?;
        let pid = process.id();
        self.persist(ConnectionConfig {
            upstream_url: Some(format!("http://127.0.0.1:{managed_port}/")),
            login_token: None,
            managed: true,
            launcher_pid: Some(pid),
            startup_log: Some(startup_log_name),
            stderr_log: Some(stderr_log_name),
        })?;
        let _ = std::thread::Builder::new()
            .name("dsh-native-reaper".into())
            .spawn(move || {
                let _ = process.wait();
            });
        for _ in 0..600 {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if !crate::daemon::is_process_running(pid as i32) {
                let stderr_hint = std::fs::read_to_string(&error_output)
                    .ok()
                    .and_then(|text| diagnose_startup_stderr(&text));
                return Err(invalid(&match stderr_hint {
                    Some(hint) => format!("dsh 启动失败：{hint}"),
                    None => "dsh 启动失败。请确认本机已安装 Node.js >= 24.9.0 并能访问 npm 源；私有启动日志保存在数据目录的 dsh/，未提交任何对话".into(),
                }));
            }
            if self.refresh_pending()?.login_token.is_some() {
                return Ok(self.status(server_port).await);
            }
        }
        // HTTP/startup observation is not ownership of the native Host's execution lifetime.
        // Retained launch state lets a later status check, even after Skerry restart, finish the handshake.
        Ok(self.status(server_port).await)
    }

    pub async fn proxy(&self, mut request: Request) -> Response {
        match self.proxy_inner(&mut request).await {
            Ok(response) => response,
            Err(error) => (
                StatusCode::BAD_GATEWAY,
                axum::Json(json!({"error":error.to_string(),"native_dsh":true,"replayed":false})),
            )
                .into_response(),
        }
    }

    async fn proxy_inner(&self, request: &mut Request) -> Result<Response, SkerryError> {
        let config = self.connection()?;
        let base = reqwest::Url::parse(
            config
                .upstream_url
                .as_deref()
                .ok_or_else(|| invalid("尚未连接 dsh Web，请先在 Wiki 配置中设置实例"))?,
        )
        .map_err(|_| invalid("dsh 连接地址无效"))?;
        let path = request.uri().path().to_owned();
        let token = if path == "/dsh/"
            && !request
                .headers()
                .get(COOKIE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| {
                    v.split(';')
                        .any(|item| item.trim().starts_with("dsh-auth-"))
                }) {
            config.login_token.as_deref()
        } else {
            None
        };
        let url = upstream_url(&base, request.uri(), token)?;
        let upgrading = request.headers().contains_key(UPGRADE);
        let inbound_upgrade = upgrading.then(|| hyper::upgrade::on(&mut *request));
        let headers = match proxy_request_headers(request.headers(), &base, upgrading)? {
            Some(headers) => headers,
            None => return Ok((StatusCode::FORBIDDEN, "forbidden").into_response()),
        };
        let body = std::mem::replace(request.body_mut(), Body::empty());
        let mut outgoing_request = self
            .client
            .request(request.method().clone(), url)
            .headers(headers);
        if !body.is_end_stream() {
            outgoing_request =
                outgoing_request.body(reqwest::Body::wrap_stream(body.into_data_stream()));
        }
        let mut response = outgoing_request.send().await.map_err(|_| {
            invalid("dsh 连接已中断；请重新连接原实例，Skerry 没有重发输入或创建会话")
        })?;
        // A stale native cookie may belong to another Host. A root GET can retry only
        // its native sign-in exchange; user RPC/prompt requests are never replayed.
        if response.status() == StatusCode::UNAUTHORIZED
            && path == "/dsh/"
            && request.method() == axum::http::Method::GET
            && token.is_none()
        {
            if let Some(token) = config.login_token.as_deref() {
                let url = upstream_url(&base, request.uri(), Some(token))?;
                let retry_headers = match proxy_request_headers(request.headers(), &base, false)? {
                    Some(headers) => headers,
                    None => return Ok((StatusCode::FORBIDDEN, "forbidden").into_response()),
                };
                response = self
                    .client
                    .get(url)
                    .headers(retry_headers)
                    .send()
                    .await
                    .map_err(|_| invalid("dsh 原生登录连接失败，请重新连接实例"))?;
            }
        }
        let status = response.status();
        let mut outgoing = forward_headers(
            response.headers(),
            upgrading && status == StatusCode::SWITCHING_PROTOCOLS,
        );
        let cookies = response
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .map(proxy_cookie)
            .collect::<Vec<_>>();
        outgoing.remove(SET_COOKIE);
        for cookie in cookies {
            outgoing.append(
                SET_COOKIE,
                HeaderValue::from_str(&cookie)
                    .map_err(|_| invalid("dsh 返回了无效的认证 Cookie"))?,
            );
        }
        if let Some(location) = response
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
        {
            outgoing.insert(
                LOCATION,
                HeaderValue::from_str(&proxy_location(location, &base))
                    .map_err(|_| invalid("dsh 返回了无效的跳转地址"))?,
            );
        }
        let body = if status == StatusCode::SWITCHING_PROTOCOLS {
            let inbound = inbound_upgrade.ok_or_else(|| invalid("dsh 返回了非预期的连接升级"))?;
            tokio::spawn(async move {
                if let (Ok(inbound), Ok(mut outbound)) = (inbound.await, response.upgrade().await) {
                    let mut inbound = TokioIo::new(inbound);
                    let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
                }
            });
            Body::empty()
        } else {
            Body::from_stream(response.bytes_stream())
        };
        let mut response = Response::new(body);
        *response.status_mut() = status;
        *response.headers_mut() = outgoing;
        Ok(response)
    }
}

fn parse_node_version(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    Some((major, minor, patch))
}

fn validate_node_version(raw: &str) -> Result<(), SkerryError> {
    let Some((major, minor, patch)) = parse_node_version(raw) else {
        return Err(invalid(
            "无法识别本机 Node.js 版本；请确认已安装 Node.js >= 24.9.0 并将其加入 PATH",
        ));
    };
    if (major, minor, patch) < MIN_NODE_VERSION {
        return Err(invalid(&format!(
            "当前 Node.js 版本为 v{major}.{minor}.{patch}，原生工作台 dsh 需要 Node.js >= {}.{}.{}；请升级 Node.js 后点击「重启服务」或重新启动 Skerry",
            MIN_NODE_VERSION.0, MIN_NODE_VERSION.1, MIN_NODE_VERSION.2
        )));
    }
    Ok(())
}

fn check_local_node_runtime() -> Result<(), SkerryError> {
    let mut cmd = std::process::Command::new("node");
    cmd.arg("-v");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.output().map_err(|_| {
        invalid("未检测到 Node.js；原生工作台 dsh 需要 Node.js >= 24.9.0，请先安装 Node.js 并重启 Skerry")
    })?;
    if !output.status.success() {
        return Err(invalid(
            "Node.js 运行异常；请确认已正确安装 Node.js >= 24.9.0 并将其加入 PATH",
        ));
    }
    validate_node_version(&String::from_utf8_lossy(&output.stdout))
}

/// Inspect managed dsh startup stderr for fatal or partial plugin activation failures
/// that leave `workspaceController` / `sessionController` unavailable even when HTTP `/` returns 200.
fn diagnose_startup_stderr(stderr: &str) -> Option<String> {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("createzstdcompress")
        || lower.contains("zstdcompress")
        || lower.contains("zstddecompress")
    {
        return Some(format!(
            "工作台核心持久化插件启动失败（当前 Node.js 不支持 node:zlib 的 zstd 压缩）。请升级 Node.js 至 >= {}.{}.{}，然后点击「重启服务」。",
            MIN_NODE_VERSION.0, MIN_NODE_VERSION.1, MIN_NODE_VERSION.2
        ));
    }
    let mentions_core_plugin = [
        "workspace-controller",
        "session-controller",
        "session-persistence-jsonl",
        "workspaceregistry",
        "workspacecontroller",
        "sessioncontroller",
        "dsh-workspace",
        "skipping profile bundle",
    ]
    .iter()
    .any(|needle| lower.contains(needle));
    let mentions_failure = [
        "error",
        "failed",
        "inactive",
        "pending",
        "syntaxerror",
        "koffi",
        "unsupported",
        "skipping profile bundle",
    ]
    .iter()
    .any(|needle| lower.contains(needle));
    if mentions_core_plugin && mentions_failure {
        let excerpt = stderr
            .lines()
            .map(str::trim)
            .find(|line| {
                let l = line.to_ascii_lowercase();
                !line.is_empty()
                    && (l.contains("error")
                        || l.contains("failed")
                        || l.contains("workspace-controller")
                        || l.contains("session-controller")
                        || l.contains("session-persistence-jsonl")
                        || l.contains("skipping profile bundle"))
            })
            .unwrap_or("核心工作台插件未能完成初始化");
        let safe_excerpt: String = excerpt
            .chars()
            .take(180)
            .collect::<String>()
            .replace("http://", "")
            .replace("https://", "");
        return Some(format!(
            "工作台核心服务未完整激活（workspaceController / sessionController 不可用）：{safe_excerpt}。请确认本机 Node.js >= {}.{}.{} 后点击「重启服务」，完整日志位于数据目录 dsh/。",
            MIN_NODE_VERSION.0, MIN_NODE_VERSION.1, MIN_NODE_VERSION.2
        ));
    }
    None
}

fn readiness_token(output: &str) -> Option<String> {
    output.lines().rev().find_map(|line| {
        let (_, address) = line.split_once("dsh web:")?;
        let url = reqwest::Url::parse(address.trim()).ok()?;
        url.query_pairs()
            .find(|(name, value)| name == "token" && !value.is_empty())
            .map(|(_, value)| value.into_owned())
    })
}

fn upstream_url(
    base: &reqwest::Url,
    uri: &Uri,
    token: Option<&str>,
) -> Result<reqwest::Url, SkerryError> {
    let path = uri
        .path()
        .strip_prefix("/dsh/")
        .ok_or_else(|| invalid("dsh 代理路径无效"))?;
    if path.starts_with('/') || path.contains('\\') {
        return Err(invalid("dsh 代理路径不能切换目标服务"));
    }
    let mut url = base.clone();
    url.set_path(&format!("/{path}"));
    url.set_query(uri.query());
    if let Some(token) = token {
        url.query_pairs_mut().append_pair("token", token);
    }
    Ok(url)
}

fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

fn parse_host_authority(raw: &str) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(&format!("http://{raw}")).ok()?;
    if url.path() != "/"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    Some(url)
}

fn same_origin_for_host(origin_raw: &str, host_authority: &reqwest::Url) -> bool {
    let Ok(origin) = reqwest::Url::parse(origin_raw) else {
        return false;
    };
    if !matches!(origin.scheme(), "http" | "https")
        || origin.path() != "/"
        || origin.query().is_some()
        || origin.fragment().is_some()
        || !origin.username().is_empty()
        || origin.password().is_some()
        || origin.host_str() != host_authority.host_str()
    {
        return false;
    }
    match host_authority.port() {
        Some(port) => origin.port_or_known_default() == Some(port),
        None => origin.port().is_none(),
    }
}

fn upstream_authority(base: &reqwest::Url) -> Result<String, SkerryError> {
    let host = base.host_str().ok_or_else(|| invalid("dsh 连接地址无效"))?;
    Ok(match base.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    })
}

/// Forward headers to loopback dsh. Loopback clients keep Host/Origin untouched;
/// non-loopback LAN clients must pass same-origin checks against their inbound Host
/// before Host/Origin are normalized to the loopback upstream so dsh's loopback
/// host guard accepts both Web and mobile LAN workbench sessions.
fn proxy_request_headers(
    source: &HeaderMap,
    base: &reqwest::Url,
    upgrading: bool,
) -> Result<Option<HeaderMap>, SkerryError> {
    let mut headers = forward_headers(source, upgrading);
    let Some(host_val) = source.get(HOST) else {
        return Ok(Some(headers));
    };
    let Ok(host_str) = host_val.to_str() else {
        return Ok(None);
    };
    let Some(host_authority) = parse_host_authority(host_str) else {
        return Ok(None);
    };
    if host_authority.host_str().is_some_and(is_loopback_host) {
        return Ok(Some(headers));
    }
    if let Some(origin_val) = source.get(ORIGIN) {
        let Ok(origin_str) = origin_val.to_str() else {
            return Ok(None);
        };
        if !same_origin_for_host(origin_str, &host_authority) {
            return Ok(None);
        }
        let upstream_origin = base.origin().ascii_serialization();
        headers.insert(
            ORIGIN,
            HeaderValue::from_str(&upstream_origin).map_err(|_| invalid("dsh 连接地址无效"))?,
        );
    }
    let upstream_host = upstream_authority(base)?;
    headers.insert(
        HOST,
        HeaderValue::from_str(&upstream_host).map_err(|_| invalid("dsh 连接地址无效"))?,
    );
    Ok(Some(headers))
}

fn forward_headers(source: &HeaderMap, upgrading: bool) -> HeaderMap {
    let nominated = source
        .get_all(CONNECTION)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(|v| v.trim().to_ascii_lowercase())
        .collect::<Vec<_>>();
    let mut headers = source.clone();
    for name in [
        "connection",
        "keep-alive",
        "proxy-authenticate",
        "proxy-authorization",
        "te",
        "trailer",
        "transfer-encoding",
        "upgrade",
    ] {
        if upgrading && matches!(name, "connection" | "upgrade") {
            continue;
        }
        headers.remove(name);
    }
    for name in nominated {
        if upgrading && name == "upgrade" {
            continue;
        }
        headers.remove(name);
    }
    headers
}

fn proxy_cookie(value: &str) -> String {
    value
        .split(';')
        .map(|part| {
            let trimmed = part.trim();
            match trimmed.split_once('=') {
                Some((key, path)) if key.eq_ignore_ascii_case("path") => {
                    format!("Path=/dsh/{}", path.trim_start_matches('/'))
                }
                _ => trimmed.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn proxy_location(value: &str, base: &reqwest::Url) -> String {
    if value.starts_with('/') && !value.starts_with("//") {
        return format!("/dsh{value}");
    }
    match reqwest::Url::parse(value) {
        Ok(url) if url.origin() == base.origin() => format!(
            "/dsh{}{}{}",
            url.path(),
            url.query().map(|v| format!("?{v}")).unwrap_or_default(),
            url.fragment().map(|v| format!("#{v}")).unwrap_or_default()
        ),
        _ => value.to_owned(),
    }
}

#[cfg(test)]
#[path = "native_dsh_tests.rs"]
mod tests;
