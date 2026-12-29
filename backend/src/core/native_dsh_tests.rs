use super::*;
use axum::http::header::{HOST, ORIGIN};
use axum::http::{HeaderValue, Uri};

#[test]
fn test_native_url_requires_explicit_loopback_http_root() {
    for bad in [
        "https://example.com/",
        "http://169.254.169.254/",
        "http://127.0.0.1.evil.test/",
        "http://user:pass@127.0.0.1:3080/",
        "file:///tmp/file",
        "http://127.0.0.1:3080/api",
        "http://0.0.0.0:3080/",
    ] {
        assert!(parse_native_url(bad).is_err(), "{bad}");
    }
    let (url, token) =
        parse_native_url("http://localhost:3080/?token=local-secret#ignored").unwrap();
    assert_eq!(url.as_str(), "http://localhost:3080/");
    assert_eq!(token.as_deref(), Some("local-secret"));
    assert!(parse_native_url("http://localhost:3080/?token=a&token=b").is_err());
}

#[test]
fn test_native_config_preserves_token_without_returning_it_in_status() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeDsh::new(dir.path()).unwrap();
    host.save_connection("http://127.0.0.1:3080/?token=private-local-token")
        .unwrap();
    let loaded = NativeDsh::new(dir.path()).unwrap();
    assert_eq!(
        loaded.connection().unwrap().login_token.as_deref(),
        Some("private-local-token")
    );
    let status = loaded.describe(false);
    let json = serde_json::to_string(&status).unwrap();
    assert!(!json.contains("private-local-token"));
    assert!(!dir.path().join("sessions").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(dir.path().join("dsh/connection.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}

#[test]
fn test_native_proxy_rewrites_only_native_cookie_and_local_redirects() {
    let base = reqwest::Url::parse("http://127.0.0.1:3080/").unwrap();
    assert_eq!(
        proxy_location("/api/login?a=1", &base),
        "/dsh/api/login?a=1"
    );
    assert_eq!(
        proxy_location("http://127.0.0.1:3080/?x=1", &base),
        "/dsh/?x=1"
    );
    assert_eq!(
        proxy_location("https://provider.example/authorize", &base),
        "https://provider.example/authorize"
    );
    assert_eq!(
        proxy_cookie("dsh-auth-a=x; HttpOnly; Path=/; SameSite=Strict"),
        "dsh-auth-a=x; HttpOnly; Path=/dsh/; SameSite=Strict"
    );
    assert_eq!(
        proxy_cookie("dsh-auth-a=x; Path=/api; Secure"),
        "dsh-auth-a=x; Path=/dsh/api; Secure"
    );
    assert_eq!(
        proxy_cookie("dsh-auth-a=x; Path=/; Expires=Wed, 12 Dec 2029 00:00:00 GMT"),
        "dsh-auth-a=x; Path=/dsh/; Expires=Wed, 12 Dec 2029 00:00:00 GMT"
    );
}

#[test]
fn test_native_upstream_path_retains_query_and_never_escapes_configured_authority() {
    let base = reqwest::Url::parse("http://127.0.0.1:3080/").unwrap();
    let uri: Uri = "/dsh/api/file?path=%2Ftmp%2Fexample.md".parse().unwrap();
    let url = upstream_url(&base, &uri, None).unwrap();
    assert_eq!(
        url.as_str(),
        "http://127.0.0.1:3080/api/file?path=%2Ftmp%2Fexample.md"
    );
    assert!(upstream_url(&base, &"/dsh//evil.example/x".parse().unwrap(), None).is_err());
    let auth = upstream_url(&base, &"/dsh/".parse().unwrap(), Some("token with spaces")).unwrap();
    assert_eq!(
        auth.query_pairs().find(|(k, _)| k == "token").unwrap().1,
        "token with spaces"
    );
}

#[test]
fn test_native_forwarding_preserves_origin_and_drops_connection_specific_headers() {
    let mut headers = HeaderMap::new();
    headers.insert(HOST, HeaderValue::from_static("localhost:9876"));
    headers.insert(ORIGIN, HeaderValue::from_static("http://localhost:9876"));
    headers.insert(
        CONNECTION,
        HeaderValue::from_static("keep-alive, x-private-hop"),
    );
    headers.insert("x-private-hop", HeaderValue::from_static("do not forward"));
    headers.insert(COOKIE, HeaderValue::from_static("dsh-auth-a=value"));
    let result = forward_headers(&headers, false);
    assert!(!result.contains_key("x-private-hop"));
    assert!(!result.contains_key(CONNECTION));
    assert_eq!(result[HOST], "localhost:9876");
    assert_eq!(result[ORIGIN], "http://localhost:9876");
    assert_eq!(result[COOKIE], "dsh-auth-a=value");
}

#[tokio::test]
async fn test_native_proxy_round_trip_stream_and_auth_cookie() {
    use axum::response::IntoResponse;
    use axum::Router;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new().fallback(|req: Request| async move {
                assert_eq!(req.headers()[HOST], "localhost:9876");
                let path = req.uri().path().to_owned();
                let query = req.uri().query().unwrap_or_default().to_owned();
                let body = axum::body::to_bytes(req.into_body(), 1024).await.unwrap();
                let mut response =
                    format!("{path}|{query}|{}", String::from_utf8_lossy(&body)).into_response();
                response.headers_mut().append(
                    SET_COOKIE,
                    HeaderValue::from_static("dsh-auth-a=signed; Path=/; HttpOnly"),
                );
                response
            }),
        )
        .await
        .unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let host = NativeDsh::new(dir.path()).unwrap();
    host.save_connection(&format!("http://127.0.0.1:{port}/?token=private"))
        .unwrap();
    let request = Request::builder()
        .method("POST")
        .uri("/dsh/api/rpc?q=1")
        .header(HOST, "localhost:9876")
        .body(Body::from("native-payload"))
        .unwrap();
    let response = host.proxy(request).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[SET_COOKIE],
        "dsh-auth-a=signed; Path=/dsh/; HttpOnly"
    );
    assert_eq!(
        axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap(),
        "/api/rpc|q=1|native-payload"
    );
    task.abort();
}

#[tokio::test]
async fn test_native_proxy_tunnels_uninterpreted_upgrade_frames() {
    use axum::extract::State;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    async fn head(stream: &mut tokio::net::TcpStream) -> Vec<u8> {
        let mut bytes = Vec::new();
        loop {
            bytes.push(stream.read_u8().await.unwrap());
            if bytes.ends_with(b"\r\n\r\n") {
                return bytes;
            }
            assert!(bytes.len() < 16384);
        }
    }
    let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_port = upstream.local_addr().unwrap().port();
    let upstream_task = tokio::spawn(async move {
        let (mut socket, _) = upstream.accept().await.unwrap();
        let headers = String::from_utf8(head(&mut socket).await)
            .unwrap()
            .to_lowercase();
        assert!(headers.starts_with("get /api/remote.mux http/1.1"));
        assert!(headers.contains("upgrade: dsh-native"));
        assert!(headers.contains("host: localhost:9876"));
        socket.write_all(b"HTTP/1.1 101 Switching Protocols\r\nConnection: upgrade\r\nUpgrade: dsh-native\r\n\r\nREADY").await.unwrap();
        let mut input = [0; 19];
        socket.read_exact(&mut input).await.unwrap();
        assert_eq!(&input, b"opaque-agent-frames");
        socket.write_all(&input).await.unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let native = Arc::new(NativeDsh::new(dir.path()).unwrap());
    native
        .save_connection(&format!("http://127.0.0.1:{upstream_port}/"))
        .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let app =
        axum::Router::new()
            .fallback(
                |State(native): State<Arc<NativeDsh>>, req: Request| async move {
                    native.proxy(req).await
                },
            )
            .with_state(native);
    let proxy_task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let operation = async {
        let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        socket.write_all(b"GET /dsh/api/remote.mux HTTP/1.1\r\nHost: localhost:9876\r\nConnection: upgrade\r\nUpgrade: dsh-native\r\n\r\n").await.unwrap();
        let headers = String::from_utf8(head(&mut socket).await).unwrap();
        assert!(headers.starts_with("HTTP/1.1 101"), "{headers}");
        let mut ready = [0; 5];
        socket.read_exact(&mut ready).await.unwrap();
        assert_eq!(&ready, b"READY");
        socket.write_all(b"opaque-agent-frames").await.unwrap();
        let mut frames = [0; 19];
        socket.read_exact(&mut frames).await.unwrap();
        assert_eq!(&frames, b"opaque-agent-frames");
    };
    let result = tokio::time::timeout(Duration::from_secs(5), operation).await;
    proxy_task.abort();
    assert!(result.is_ok(), "native upgrade failed or stalled");
    upstream_task.await.unwrap();
}

#[tokio::test]
async fn test_native_auth_refresh_never_replays_a_prompt_request() {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    let count = Arc::new(AtomicUsize::new(0));
    let observed = count.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let app = axum::Router::new().fallback(move |req: Request| {
            let count = observed.clone();
            async move {
                count.fetch_add(1, Ordering::SeqCst);
                if req.uri().path() == "/" && req.uri().query() == Some("token=private") {
                    (StatusCode::SEE_OTHER, [(LOCATION, "./")], "").into_response()
                } else {
                    (StatusCode::UNAUTHORIZED, "native sign-in required").into_response()
                }
            }
        });
        axum::serve(listener, app).await.unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let native = NativeDsh::new(dir.path()).unwrap();
    native
        .save_connection(&format!("http://127.0.0.1:{port}/?token=private"))
        .unwrap();
    let root = Request::builder()
        .uri("/dsh/")
        .header(COOKIE, "dsh-auth-old=stale")
        .body(Body::empty())
        .unwrap();
    assert_eq!(native.proxy(root).await.status(), StatusCode::SEE_OTHER);
    assert_eq!(count.load(Ordering::SeqCst), 2);
    let prompt = Request::builder()
        .method("POST")
        .uri("/dsh/api/session")
        .header(COOKIE, "dsh-auth-old=stale")
        .body(Body::from("do-not-replay"))
        .unwrap();
    assert_eq!(
        native.proxy(prompt).await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(count.load(Ordering::SeqCst), 3);
    task.abort();
}

#[test]
fn test_native_connection_change_cannot_overwrite_an_active_launch() {
    let dir = tempfile::tempdir().unwrap();
    let native = NativeDsh::new(dir.path()).unwrap();
    let guard = native.launch_lock.try_lock().unwrap();
    assert!(native.save_connection("http://127.0.0.1:3080/").is_err());
    drop(guard);
    assert!(native.save_connection("http://127.0.0.1:3080/").is_ok());
}

#[test]
fn test_native_readiness_can_recover_after_skerry_request_or_process_ends() {
    let dir = tempfile::tempdir().unwrap();
    let native = NativeDsh::new(dir.path()).unwrap();
    let name = "startup-fixture.private.log";
    native
        .persist(ConnectionConfig {
            upstream_url: Some("http://127.0.0.1:3080/".into()),
            login_token: None,
            managed: true,
            launcher_pid: Some(123),
            startup_log: Some(name.into()),
            stderr_log: None,
        })
        .unwrap();
    drop(native);
    std::fs::write(
        dir.path().join("dsh").join(name),
        "dsh web: http://127.0.0.1:9876/dsh/?token=fixture-token\n",
    )
    .unwrap();
    let native = NativeDsh::new(dir.path()).unwrap();
    let value = native.refresh_pending().unwrap();
    assert_eq!(value.login_token.as_deref(), Some("fixture-token"));
    assert!(value.startup_log.is_none());
    assert!(native.describe(true).managed);
}

#[tokio::test]
async fn test_native_status_requires_login_and_does_not_launch_another_host() {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let app = axum::Router::new().fallback(move |req: Request| {
            let observed = observed.clone();
            async move {
                assert_eq!(req.method(), "GET");
                assert_eq!(req.uri().path(), "/");
                observed.fetch_add(1, Ordering::SeqCst);
                (StatusCode::UNAUTHORIZED, "native sign-in required")
            }
        });
        axum::serve(listener, app).await.unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let native = NativeDsh::new(dir.path()).unwrap();
    native
        .save_connection(&format!("http://127.0.0.1:{port}/?token=old-token"))
        .unwrap();
    std::fs::write(
        dir.path().join("dsh/model-import.done.json.failed.json"),
        "{}",
    )
    .unwrap();
    let status = native.status(9876).await;
    assert!(!status.connected, "401 must never count as logged in");
    assert!(status.reachable);
    assert_eq!(status.connection_state, DshConnectionState::AuthRequired);
    assert!(status.message.unwrap().contains("401"));
    let status = native
        .start(
            9876,
            dir.path(),
            "http://127.0.0.1:9876/v1/mcp/knowledge",
            &BTreeMap::new(),
            None,
        )
        .await
        .unwrap();
    assert_eq!(status.connection_state, DshConnectionState::AuthRequired);
    assert!(!dir.path().join("dsh/native.patch.json").exists());
    assert!(!serde_json::to_string(&status)
        .unwrap()
        .contains("old-token"));
    assert!(calls.load(Ordering::SeqCst) <= 4);
    task.abort();
}

#[tokio::test]
async fn test_native_status_verifies_login_cookie_instead_of_trusting_redirects() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let app = axum::Router::new().fallback(|req: Request| async move {
            assert_eq!(req.method(), "GET");
            assert_eq!(req.uri().path(), "/");
            if req
                .headers()
                .get(COOKIE)
                .is_some_and(|h| h == "dsh-auth-fixture=accepted")
            {
                (StatusCode::OK, "native index").into_response()
            } else if req.uri().query() == Some("token=valid-token") {
                (
                    StatusCode::SEE_OTHER,
                    [
                        (LOCATION, "./"),
                        (SET_COOKIE, "dsh-auth-fixture=accepted; Path=/; HttpOnly"),
                    ],
                    "",
                )
                    .into_response()
            } else if req.uri().query() == Some("token=redirect-only") {
                (StatusCode::SEE_OTHER, [(LOCATION, "./")], "").into_response()
            } else {
                (StatusCode::UNAUTHORIZED, "not signed in").into_response()
            }
        });
        axum::serve(listener, app).await.unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let native = NativeDsh::new(dir.path()).unwrap();
    native
        .save_connection(&format!("http://127.0.0.1:{port}/?token=valid-token"))
        .unwrap();
    let status = native.status(9876).await;
    assert!(status.connected);
    assert_eq!(status.connection_state, DshConnectionState::Ready);
    native
        .save_connection(&format!("http://127.0.0.1:{port}/?token=redirect-only"))
        .unwrap();
    assert!(!native.status(9876).await.connected);
    task.abort();
}

#[tokio::test]
async fn test_native_status_distinguishes_unavailable_and_unreachable() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        axum::serve(
            listener,
            axum::Router::new().fallback(|| async { StatusCode::SERVICE_UNAVAILABLE }),
        )
        .await
        .unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let native = NativeDsh::new(dir.path()).unwrap();
    native
        .save_connection(&format!("http://127.0.0.1:{port}/"))
        .unwrap();
    let status = native.status(9876).await;
    assert!(!status.connected);
    assert!(status.reachable);
    assert_eq!(status.connection_state, DshConnectionState::Unavailable);
    task.abort();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let unused = listener.local_addr().unwrap().port();
    drop(listener);
    native
        .save_connection(&format!("http://127.0.0.1:{unused}/"))
        .unwrap();
    let status = native.status(9876).await;
    assert!(!status.connected);
    assert!(!status.reachable);
    assert_eq!(status.connection_state, DshConnectionState::Unreachable);
}

#[test]
fn test_native_workspace_is_stable_and_separate_from_dsh_config() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeDsh::new(dir.path()).unwrap();
    let path = host.describe(false).workspace_directory.unwrap();
    assert!(path.is_dir());
    assert_eq!(
        path,
        crate::paths::canonicalize_clean(dir.path())
            .unwrap()
            .join("workspaces")
            .join("Skerry")
    );
    assert_eq!(host.describe(false).workspace_directory, Some(path));
    assert!(!dir.path().join("sessions").exists());
}

#[cfg(unix)]
#[test]
fn test_native_workspace_refuses_redirect_without_disabling_settings() {
    let dir = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(external.path(), dir.path().join("workspaces")).unwrap();
    let host = NativeDsh::new(dir.path()).unwrap();
    assert!(host.describe(false).workspace_directory.is_none());
    assert!(!external.path().join("Skerry").exists());
}

#[test]
fn test_native_proxy_normalizes_same_origin_lan_headers_and_rejects_cross_origin() {
    let base = reqwest::Url::parse("http://127.0.0.1:3080/").unwrap();

    // Loopback clients preserve Host and Origin verbatim.
    let mut local = HeaderMap::new();
    local.insert(HOST, HeaderValue::from_static("localhost:9876"));
    local.insert(ORIGIN, HeaderValue::from_static("http://localhost:9876"));
    let forwarded = proxy_request_headers(&local, &base, true).unwrap().unwrap();
    assert_eq!(forwarded[HOST], "localhost:9876");
    assert_eq!(forwarded[ORIGIN], "http://localhost:9876");

    // LAN client with matching Origin normalizes Host and Origin to loopback upstream.
    let mut lan = HeaderMap::new();
    lan.insert(HOST, HeaderValue::from_static("192.168.1.10:9876"));
    lan.insert(ORIGIN, HeaderValue::from_static("http://192.168.1.10:9876"));
    lan.insert(COOKIE, HeaderValue::from_static("dsh-auth-a=value"));
    let forwarded = proxy_request_headers(&lan, &base, true).unwrap().unwrap();
    assert_eq!(forwarded[HOST], "127.0.0.1:3080");
    assert_eq!(forwarded[ORIGIN], "http://127.0.0.1:3080");
    assert_eq!(forwarded[COOKIE], "dsh-auth-a=value");

    // LAN client without Origin normalizes Host and does not invent an Origin.
    let mut lan_no_origin = HeaderMap::new();
    lan_no_origin.insert(HOST, HeaderValue::from_static("192.168.1.10:9876"));
    let forwarded = proxy_request_headers(&lan_no_origin, &base, false)
        .unwrap()
        .unwrap();
    assert_eq!(forwarded[HOST], "127.0.0.1:3080");
    assert!(!forwarded.contains_key(ORIGIN));

    // HTTPS default-port reverse proxy passes same-origin check.
    let mut https_host = HeaderMap::new();
    https_host.insert(HOST, HeaderValue::from_static("skerry.example.com"));
    https_host.insert(
        ORIGIN,
        HeaderValue::from_static("https://skerry.example.com"),
    );
    let forwarded = proxy_request_headers(&https_host, &base, true)
        .unwrap()
        .unwrap();
    assert_eq!(forwarded[HOST], "127.0.0.1:3080");
    assert_eq!(forwarded[ORIGIN], "http://127.0.0.1:3080");

    // Cross-origin or port-mismatched LAN Origin must be refused.
    for bad_origin in [
        "http://evil.example:9876",
        "http://192.168.1.10",
        "http://192.168.1.10:8080",
        "ftp://192.168.1.10:9876",
    ] {
        let mut hostile = HeaderMap::new();
        hostile.insert(HOST, HeaderValue::from_static("192.168.1.10:9876"));
        hostile.insert(ORIGIN, HeaderValue::from_str(bad_origin).unwrap());
        assert!(
            proxy_request_headers(&hostile, &base, true)
                .unwrap()
                .is_none(),
            "expected {bad_origin} to be rejected"
        );
    }
}

#[tokio::test]
async fn test_native_proxy_lan_round_trip_and_cross_origin_403() {
    use axum::response::IntoResponse;
    use axum::Router;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let expected_host = format!("127.0.0.1:{port}");
    let expected_origin = format!("http://127.0.0.1:{port}");
    let expected_host_task = expected_host.clone();
    let expected_origin_task = expected_origin.clone();
    let task = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new().fallback(move |req: Request| {
                let expected_host = expected_host_task.clone();
                let expected_origin = expected_origin_task.clone();
                async move {
                    assert_eq!(req.headers()[HOST], expected_host);
                    assert_eq!(req.headers()[ORIGIN], expected_origin);
                    StatusCode::OK.into_response()
                }
            }),
        )
        .await
        .unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let host = NativeDsh::new(dir.path()).unwrap();
    host.save_connection(&format!("http://127.0.0.1:{port}/"))
        .unwrap();

    let allowed = Request::builder()
        .method("POST")
        .uri("/dsh/api/session/list")
        .header(HOST, "192.168.1.10:9876")
        .header(ORIGIN, "http://192.168.1.10:9876")
        .body(Body::from("{}"))
        .unwrap();
    assert_eq!(host.proxy(allowed).await.status(), StatusCode::OK);

    let denied = Request::builder()
        .method("POST")
        .uri("/dsh/api/session/list")
        .header(HOST, "192.168.1.10:9876")
        .header(ORIGIN, "http://evil.example:9876")
        .body(Body::from("{}"))
        .unwrap();
    assert_eq!(host.proxy(denied).await.status(), StatusCode::FORBIDDEN);
    task.abort();
}

#[test]
fn test_parse_and_validate_node_version_enforces_dsh_minimum() {
    assert_eq!(parse_node_version("v24.9.0\n"), Some((24, 9, 0)));
    assert_eq!(parse_node_version("v26.14.0-rc.1"), Some((26, 14, 0)));
    assert_eq!(parse_node_version("not-a-version"), None);

    assert!(validate_node_version("v24.9.0").is_ok());
    assert!(validate_node_version("v24.10.1").is_ok());
    assert!(validate_node_version("v26.14.0").is_ok());

    for old in ["v18.20.0", "v20.18.1", "v22.14.0", "v24.8.9"] {
        let err = validate_node_version(old).unwrap_err().to_string();
        assert!(err.contains("24.9.0"), "{old} => {err}");
    }
    assert!(validate_node_version("invalid").is_err());
}

#[test]
fn test_diagnose_startup_stderr_detects_zstd_and_controller_failures() {
    let zstd_err = "SyntaxError: The requested module 'node:zlib' does not provide an export named 'createZstdCompress'";
    let diagnosed = diagnose_startup_stderr(zstd_err).expect("should diagnose zstd error");
    assert!(diagnosed.contains("24.9.0"));

    let controller_err = "dsh web: inactive entries:\n  - workspace-controller (@deepseek-ai/dsh-api-workspace-controller): pending\n  - session-persistence-jsonl: failed with Error: koffi failed";
    let diagnosed =
        diagnose_startup_stderr(controller_err).expect("should diagnose controller failure");
    assert!(diagnosed.contains("workspaceController"));

    let benign =
        "[llm-deepseek-account] model listing from https://api.deepseek.com/models loaded 2 model(s)\n";
    assert!(diagnose_startup_stderr(benign).is_none());
}

#[tokio::test]
async fn test_managed_status_surfaces_stderr_plugin_failure_even_when_root_returns_200() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        axum::serve(
            listener,
            axum::Router::new().fallback(|| async { StatusCode::OK }),
        )
        .await
        .unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let native = NativeDsh::new(dir.path()).unwrap();
    let stderr_name = "startup-test1234.private.stderr.log";
    std::fs::write(
        dir.path().join("dsh").join(stderr_name),
        "SyntaxError: The requested module 'node:zlib' does not provide an export named 'createZstdCompress'\n",
    )
    .unwrap();
    native
        .persist(ConnectionConfig {
            upstream_url: Some(format!("http://127.0.0.1:{port}/")),
            login_token: Some("tok".into()),
            managed: true,
            launcher_pid: None,
            startup_log: None,
            stderr_log: Some(stderr_name.into()),
        })
        .unwrap();

    let status = native.status(9876).await;
    assert!(!status.connected);
    assert!(status.reachable);
    assert_eq!(status.connection_state, DshConnectionState::Unavailable);
    assert!(status
        .message
        .as_deref()
        .unwrap_or_default()
        .contains("24.9.0"));
    task.abort();
}

#[tokio::test]
async fn test_restart_refuses_external_unmanaged_dsh_instance() {
    let dir = tempfile::tempdir().unwrap();
    let native = NativeDsh::new(dir.path()).unwrap();
    native
        .save_connection("http://127.0.0.1:3080/?token=ext")
        .unwrap();
    let err = native
        .restart(
            9876,
            dir.path(),
            "http://127.0.0.1:9876/v1/mcp/knowledge",
            &BTreeMap::new(),
            None,
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("外部 dsh 实例"));
}
