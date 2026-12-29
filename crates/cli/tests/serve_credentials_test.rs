//! The CLI must publish exactly the credentials its server accepts.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};

/// `operator` sits in the calling test's temp directory. The child gets a
/// temp directory beside it, so what the child leaves there (its empty git
/// config) is removed with the test's own directory.
fn serve(repo: &Path, operator: &Path) -> tokio::process::Command {
    let child_tmp = operator.with_file_name("child-tmp");
    std::fs::create_dir_all(&child_tmp).unwrap();
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_kranz"));
    command
        .env("TMPDIR", &child_tmp)
        .env("TEMP", &child_tmp)
        .env("TMP", &child_tmp)
        .arg("--repo")
        .arg(repo)
        .args(["serve", "--host", "127.0.0.1", "--read-auth"])
        .env("KRANZ_HOME", operator)
        .env_remove("KRANZ_TOKEN")
        .env_remove("KRANZ_READ_TOKEN")
        .kill_on_drop(true);
    command
}

#[tokio::test]
async fn serve_rejects_invalid_read_credentials_before_binding_or_publishing() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    let operator = temp.path().join("operator");
    let occupied = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = occupied.local_addr().unwrap().port().to_string();
    for from_env in [false, true] {
        for read in ["", "dummy-mutation", "dummy read"] {
            let mut command = serve(&repo, &operator);
            command
                .args(["--port", &port])
                .env("KRANZ_TOKEN", "dummy-mutation");
            if from_env {
                command.env("KRANZ_READ_TOKEN", read);
            } else {
                let read_token_path = temp.path().join("invalid-read.token");
                std::fs::write(&read_token_path, read).unwrap();
                command.arg("--read-token-file").arg(&read_token_path);
            }
            let output = tokio::time::timeout(Duration::from_secs(10), command.output())
                .await
                .expect("invalid credentials must exit promptly")
                .unwrap();
            assert!(!output.status.success());
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains("--read-token-file / KRANZ_READ_TOKEN"),
                "{stderr}"
            );
            assert!(
                !stderr.contains("failed to bind"),
                "validate before binding"
            );
            assert!(
                !stderr.contains("dummy-mutation"),
                "do not echo credentials"
            );
            assert!(
                output.stdout.is_empty(),
                "do not announce an invalid server"
            );
            assert!(!repo.join(".kranz/serve.token").exists());
            assert!(!repo.join(".kranz/serve.read.token").exists());
            assert!(!repo.join(".kranz/serve.grant.key").exists());
            assert!(!repo.join(".kranz/serve.addr").exists());
            assert!(!operator.join("serve").exists());
        }
    }
}

#[tokio::test]
async fn serve_published_read_credential_matches_live_server() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    assert!(std::process::Command::new("git")
        .args(["init", "-q"])
        .arg(&repo)
        .status()
        .unwrap()
        .success());
    let mutation_token_path = temp.path().join("mutation.token");
    std::fs::write(&mutation_token_path, "dummy-mutation").unwrap();
    let read_token_path = temp.path().join("read.token");
    std::fs::write(&read_token_path, "dummy-read").unwrap();
    let mut command = serve(&repo, &temp.path().join("operator"));
    // Explicit file flags win over an invalid environment value.
    command
        .args(["--port", "0"])
        .arg("--token-file")
        .arg(&mutation_token_path)
        .arg("--read-token-file")
        .arg(&read_token_path)
        .env("KRANZ_READ_TOKEN", "")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command.spawn().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let url = tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(line) = lines.next_line().await.unwrap() {
            if let Some(url) = line.strip_prefix("kranz server on ") {
                return url.to_owned();
            }
        }
        panic!("server exited without announcing its address");
    })
    .await
    .unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let response = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match client
                .get(format!("{url}api/read-token"))
                .header("x-kranz-token", "dummy-read")
                .send()
                .await
            {
                Ok(response) => break response,
                Err(_) => tokio::time::sleep(Duration::from_millis(10)).await,
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let body: serde_json::Value = response.json().await.unwrap();
    let published = std::fs::read_to_string(repo.join(".kranz/serve.read.token")).unwrap();
    assert_eq!(published, "dummy-read");
    assert_eq!(body["token"], published);
    // The bound address is recorded beside the repo token so `kranz release`
    // offers that token to this listener only.
    let recorded: std::net::SocketAddr = std::fs::read_to_string(repo.join(".kranz/serve.addr"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        Some(recorded.port()),
        reqwest::Url::parse(&url.to_string()).unwrap().port()
    );
    let grant_key_path = repo.join(".kranz/serve.grant.key");
    let grant_key = std::fs::read_to_string(&grant_key_path).unwrap();
    assert!(grant_key.starts_with("sgk_"));
    assert_eq!(grant_key.len(), 68);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::symlink_metadata(&grant_key_path)
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let response = client
        .post(format!("{url}api/queue/drain"))
        .header("x-kranz-token", &published)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::UNAUTHORIZED);
    child.kill().await.unwrap();
}

// ---------------------------------------------------------------------------
// ms-1-fix-1-1: tokens come from a file or the environment, never argv, and
// are printed only once, only with --show-tokens.
// ---------------------------------------------------------------------------

/// A value distinctive enough that it cannot collide with a pre-existing
/// string elsewhere in stdout/stderr, and that is obviously not a real
/// secret if it ever leaked into a log.
fn probe_value(label: &str) -> String {
    format!("serve-secret-probe-{label}-{}", std::process::id())
}

#[tokio::test]
async fn serve_secret_token_argv_refused() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    let operator = temp.path().join("operator");
    let mutation_value = probe_value("mutation");
    let mut command = serve(&repo, &operator);
    command.args(["--token", &mutation_value]);
    let output = tokio::time::timeout(Duration::from_secs(10), command.output())
        .await
        .expect("refusal must happen before binding")
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--token-file"), "{stderr}");
    assert!(stderr.contains("KRANZ_TOKEN"), "{stderr}");
    assert!(!stderr.contains(&mutation_value), "{stderr}");
    assert!(output.stdout.is_empty());
    assert!(!repo.join(".kranz/serve.token").exists());
    assert!(!repo.join(".kranz/serve.read.token").exists());
    assert!(!operator.join("serve").exists());
}

#[tokio::test]
async fn serve_secret_read_token_argv_refused() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    let operator = temp.path().join("operator");
    let read_value = probe_value("read");
    let mut command = serve(&repo, &operator);
    command.args(["--read-token", &read_value]);
    let output = tokio::time::timeout(Duration::from_secs(10), command.output())
        .await
        .expect("refusal must happen before binding")
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--read-token-file"), "{stderr}");
    assert!(stderr.contains("KRANZ_READ_TOKEN"), "{stderr}");
    assert!(!stderr.contains(&read_value), "{stderr}");
    assert!(output.stdout.is_empty());
    assert!(!repo.join(".kranz/serve.token").exists());
    assert!(!repo.join(".kranz/serve.read.token").exists());
    assert!(!operator.join("serve").exists());
}

#[tokio::test]
async fn serve_secret_release_token_argv_refused() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    let mutation_value = probe_value("release");
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_kranz"));
    command
        .env("KRANZ_HOME", temp.path().join("operator"))
        .env_remove("KRANZ_TOKEN")
        .arg("--repo")
        .arg(&repo)
        .args(["release", "--token", &mutation_value])
        .kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(10), command.output())
        .await
        .expect("refusal must happen promptly")
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--token-file"), "{stderr}");
    assert!(stderr.contains("KRANZ_TOKEN"), "{stderr}");
    assert!(!stderr.contains(&mutation_value), "{stderr}");
    assert!(output.stdout.is_empty());
}

async fn wait_for_url(
    child: &mut tokio::process::Child,
) -> (
    String,
    tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
) {
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let url = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let line = lines
                .next_line()
                .await
                .unwrap()
                .expect("server exited without announcing its address");
            if let Some(url) = line.strip_prefix("kranz server on ") {
                return url.to_owned();
            }
        }
    })
    .await
    .unwrap();
    (url, lines)
}

#[tokio::test]
async fn serve_secret_file_tokens_authenticate_live_server() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    assert!(std::process::Command::new("git")
        .args(["init", "-q"])
        .arg(&repo)
        .status()
        .unwrap()
        .success());
    let mutation_value = probe_value("file-mutation");
    let read_value = probe_value("file-read");
    let mutation_token_path = temp.path().join("mutation.token");
    std::fs::write(&mutation_token_path, format!("{mutation_value}\n")).unwrap();
    let read_token_path = temp.path().join("read.token");
    std::fs::write(&read_token_path, format!("{read_value}\n")).unwrap();

    let mut command = serve(&repo, &temp.path().join("operator"));
    command
        .args(["--port", "0"])
        .arg("--token-file")
        .arg(&mutation_token_path)
        .arg("--read-token-file")
        .arg(&read_token_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command.spawn().unwrap();
    let (url, _lines) = wait_for_url(&mut child).await;

    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let response = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match client
                .post(format!("{url}api/queue/drain"))
                .header("x-kranz-token", &mutation_value)
                .send()
                .await
            {
                Ok(response) => break response,
                Err(_) => tokio::time::sleep(Duration::from_millis(10)).await,
            }
        }
    })
    .await
    .unwrap();
    assert_ne!(response.status(), reqwest::StatusCode::UNAUTHORIZED);

    let response = client
        .get(format!("{url}api/read-token"))
        .header("x-kranz-token", &read_value)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let body: serde_json::Value = response.json().await.unwrap();
    assert_eq!(body["token"], read_value);

    child.kill().await.unwrap();
}

#[tokio::test]
async fn serve_secret_env_tokens_never_printed() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    assert!(std::process::Command::new("git")
        .args(["init", "-q"])
        .arg(&repo)
        .status()
        .unwrap()
        .success());
    let mutation_value = probe_value("env-mutation");
    let read_value = probe_value("env-read");

    let mut command = serve(&repo, &temp.path().join("operator"));
    command
        .args(["--port", "0"])
        .env("KRANZ_TOKEN", &mutation_value)
        .env("KRANZ_READ_TOKEN", &read_value)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command.spawn().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();

    let mut saw_token_file_line = false;
    let mut saw_read_token_file_line = false;
    tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(line) = lines.next_line().await.unwrap() {
            assert!(!line.contains(&mutation_value), "{line}");
            assert!(!line.contains(&read_value), "{line}");
            if line.contains("mutation token written to") {
                saw_token_file_line = true;
            }
            if line.contains("read token written to") {
                saw_read_token_file_line = true;
            }
            if saw_token_file_line && saw_read_token_file_line {
                break;
            }
        }
    })
    .await
    .expect("server must announce its token files promptly");
    assert!(saw_token_file_line);
    assert!(saw_read_token_file_line);

    child.kill().await.unwrap();
}

#[tokio::test]
async fn serve_secret_show_tokens_prints_each_value_once() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    assert!(std::process::Command::new("git")
        .args(["init", "-q"])
        .arg(&repo)
        .status()
        .unwrap()
        .success());
    let mutation_value = probe_value("show-mutation");
    let read_value = probe_value("show-read");

    let mut command = serve(&repo, &temp.path().join("operator"));
    command
        .args(["--port", "0", "--show-tokens"])
        .env("KRANZ_TOKEN", &mutation_value)
        .env("KRANZ_READ_TOKEN", &read_value)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command.spawn().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();

    let mut collected = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(line) = lines.next_line().await.unwrap() {
            collected.push(line.clone());
            if line.starts_with("read token:") {
                break;
            }
        }
    })
    .await
    .expect("server must print both tokens promptly");

    let output = collected.join("\n");
    assert_eq!(
        output.matches(mutation_value.as_str()).count(),
        1,
        "{output}"
    );
    assert_eq!(output.matches(read_value.as_str()).count(), 1, "{output}");

    child.kill().await.unwrap();
}
