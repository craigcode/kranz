//! Kranz Mission Control desktop shell.
//!
//! On startup the app binds a free localhost port and embeds the kranz
//! server on that very listener — the port is never released back to the
//! OS for someone else to snipe — then builds the main window
//! programmatically so it can carry an initialization script announcing
//! that port to the frontend (`window.__KRANZ_SERVER__` — the UI reads
//! only that global; the `get_server_url` / `get_repo_root` commands exist
//! as an IPC fallback).

use std::net::TcpListener;
use std::path::PathBuf;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// Managed state exposed to the frontend via IPC commands.
struct ServerInfo {
    url: String,
    repo_root: PathBuf,
}

/// Base URL of the embedded kranz server, e.g. `http://127.0.0.1:52341`.
#[tauri::command]
fn get_server_url(state: tauri::State<'_, ServerInfo>) -> String {
    state.url.clone()
}

/// Absolute path of the kranz repo the embedded server is reading.
#[tauri::command]
fn get_repo_root(state: tauri::State<'_, ServerInfo>) -> String {
    state.repo_root.display().to_string()
}

/// Repo root resolution order: `KRANZ_REPO` env var, first non-flag CLI arg,
/// current working directory.
fn resolve_repo_root() -> PathBuf {
    let raw = std::env::var("KRANZ_REPO")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::args()
                .nth(1)
                .filter(|a| !a.starts_with('-'))
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| {
            std::env::current_dir().expect("cannot resolve current working directory")
        });
    // Best-effort absolutization so the server and `get_repo_root` report a
    // stable path regardless of where the app was launched from.
    std::fs::canonicalize(&raw).unwrap_or(raw)
}

/// Bind 127.0.0.1:0 so the OS picks a free port, and KEEP the listener: the
/// embedded server serves on this exact socket, so the port can never be
/// re-taken between selection and bind — the old pick-then-release dance had
/// precisely that TOCTOU window.
fn bind_free_port() -> TcpListener {
    TcpListener::bind(("127.0.0.1", 0)).expect("failed to bind 127.0.0.1:0")
}

/// Serve the kranz REST/WS API (docs/protocol.md) on an already-bound
/// listener until the process exits. `static_dir: None`: the webview loads
/// the bundled frontend itself and talks to the server for /api only. The
/// shutdown future never fires: a desktop shell has no ctrl-c lifetime to
/// honor — the app exiting IS the shutdown.
///
/// `read_auth: true` arms the read gate even on the loopback bind: the
/// desktop port is a long-lived local server and mission reads
/// (state/transcripts) should not be open to every local process. The
/// webview authenticates with the per-launch mutation token it already
/// holds (accepted on gated reads), so no frontend change is needed.
async fn embedded_serve(
    repo_root: PathBuf,
    listener: TcpListener,
    token: String,
) -> anyhow::Result<()> {
    // tokio's `from_std` requires the std listener to be nonblocking first.
    listener.set_nonblocking(true)?;
    let listener = tokio::net::TcpListener::from_std(listener)?;
    let host = std::sync::Arc::new(kranz_server::MissionHost::new(repo_root));
    kranz_server::serve_multi_on_listener_with_options(
        std::sync::Arc::new(kranz_server::MultiRepoHost::with_host(host)),
        listener,
        None,
        kranz_server::MutationAuthority::new(token)?,
        None,
        kranz_server::ServeOptions {
            development_origins: cfg!(debug_assertions),
            ..Default::default()
        },
        std::future::pending::<()>(),
    )
    .await
}

/// Return true only for the bundled desktop app origins (and the Vite dev
/// server origin in debug builds). Any external navigation in the main
/// webview is refused so untrusted pages cannot load inside the shell.
fn is_allowed_navigation_url(url: &tauri::Url, allow_dev_origins: bool) -> bool {
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    match (url.scheme(), url.host_str(), url.port_or_known_default()) {
        ("tauri", Some("localhost"), None) => true,
        ("http", Some("tauri.localhost"), Some(80)) => true,
        ("https", Some("tauri.localhost"), Some(443)) => true,
        ("http", Some("localhost" | "127.0.0.1"), Some(5173)) => allow_dev_origins,
        _ => false,
    }
}

/// Build the pre-load initialization script that exposes the embedded server
/// URL and per-launch mutation token ONLY to the bundled app origins (and the
/// local Vite dev origin in debug builds).
fn build_init_script(url: &str, token: &str, allow_dev_origins: bool) -> String {
    let mut allowed_origins = vec![
        "tauri://localhost",
        "http://tauri.localhost",
        "https://tauri.localhost",
    ];
    if allow_dev_origins {
        allowed_origins.push("http://localhost:5173");
        allowed_origins.push("http://127.0.0.1:5173");
    }
    let origin_check = allowed_origins
        .iter()
        .map(|origin| {
            format!(
                "o === {}",
                serde_json::to_string(origin).expect("a string always serializes")
            )
        })
        .collect::<Vec<_>>()
        .join(" || ");
    format!(
        "(function(){{var o=window.location.origin;if({origin_check}){{window.__KRANZ_SERVER__={};window.__KRANZ_TOKEN__={};}}}})();",
        serde_json::to_string(url).expect("a string always serializes"),
        serde_json::to_string(token).expect("a string always serializes"),
    )
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_server_url, get_repo_root])
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }

            let repo_root = resolve_repo_root();
            let listener = bind_free_port();
            let port = listener
                .local_addr()
                .expect("listener has no local addr")
                .port();
            let url = format!("http://127.0.0.1:{port}");
            // Per-launch mutation token (protocol "Authority: mutation
            // token"): every POST /api/... must carry it, so other local
            // processes cannot steer missions through our embedded server.
            let token = kranz_server::generate_token();
            log::info!(
                "starting embedded kranz server on {url} (repo root: {})",
                repo_root.display()
            );

            // Embedded REST/WS server on the listener we already hold.
            {
                let repo_root = repo_root.clone();
                let token = token.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = embedded_serve(repo_root, listener, token).await {
                        log::error!("embedded kranz server exited: {err:#}");
                    }
                });
            }

            app.manage(ServerInfo {
                url: url.clone(),
                repo_root,
            });

            // The port is only known at runtime, so the main window is built
            // here (not in tauri.conf.json) to attach an initialization
            // script that runs before any frontend code.
            let init_script = build_init_script(&url, &token, cfg!(debug_assertions));
            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Kranz Mission Control")
                .inner_size(1280.0, 800.0)
                .min_inner_size(1000.0, 640.0)
                .on_navigation(|url| is_allowed_navigation_url(url, cfg!(debug_assertions)))
                .initialization_script(&init_script)
                .build()?;

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &str) -> tauri::Url {
        tauri::Url::parse(raw).expect("valid test url")
    }

    #[test]
    fn navigation_allows_only_bundled_origins_in_release() {
        for allowed in [
            "tauri://localhost",
            "tauri://localhost/index.html#/m/1",
            "http://tauri.localhost",
            "http://tauri.localhost/assets/app.js",
            "https://tauri.localhost",
            "https://tauri.localhost:443/",
        ] {
            assert!(
                is_allowed_navigation_url(&parse(allowed), false),
                "expected bundled origin {allowed} to be allowed"
            );
        }

        for rejected in [
            "http://localhost:5173/",
            "http://127.0.0.1:5173/",
            "https://example.com/",
            "http://tauri.localhost.evil.com/",
            "https://tauri.localhost:8443/",
            "tauri://localhost:1234/",
            "http://user@tauri.localhost/",
            "file:///etc/passwd",
            "data:text/html,<h1>hi</h1>",
            "javascript:alert(1)",
        ] {
            assert!(
                !is_allowed_navigation_url(&parse(rejected), false),
                "expected {rejected} to be rejected in release mode"
            );
        }
    }

    #[test]
    fn navigation_allows_vite_dev_origins_only_in_debug() {
        assert!(is_allowed_navigation_url(
            &parse("http://localhost:5173/index.html"),
            true
        ));
        assert!(is_allowed_navigation_url(
            &parse("http://127.0.0.1:5173/"),
            true
        ));
        assert!(!is_allowed_navigation_url(
            &parse("http://localhost:5174/"),
            true
        ));
        assert!(!is_allowed_navigation_url(
            &parse("https://localhost:5173/"),
            true
        ));
        assert!(!is_allowed_navigation_url(
            &parse("https://example.com/"),
            true
        ));
    }

    #[test]
    fn init_script_guards_token_injection_by_origin() {
        let release = build_init_script("http://127.0.0.1:4560", "tok-123", false);
        assert!(release.contains("window.location.origin"));
        assert!(release.contains("\"tauri://localhost\""));
        assert!(release.contains("\"http://tauri.localhost\""));
        assert!(release.contains("\"https://tauri.localhost\""));
        assert!(!release.contains("localhost:5173"));
        assert!(!release.contains("127.0.0.1:5173"));
        assert!(release.contains("window.__KRANZ_SERVER__=\"http://127.0.0.1:4560\""));
        assert!(release.contains("window.__KRANZ_TOKEN__=\"tok-123\""));

        let debug = build_init_script("http://127.0.0.1:4560", "tok-123", true);
        assert!(debug.contains("\"http://localhost:5173\""));
        assert!(debug.contains("\"http://127.0.0.1:5173\""));
    }
}
