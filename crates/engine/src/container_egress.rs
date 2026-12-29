//! Non-bypassable per-host egress for Docker worker sessions.
//!
//! A worker with `provider: container`, `enforce: fs+net`, and a non-empty
//! allowlist joins a unique Docker `--internal` network. The only peer is a
//! trusted relay that also joins Docker's ordinary bridge. The relay injects
//! a random bearer token into CONNECT and forwards it to the host-side
//! [`crate::egress_proxy::EgressProxy`]; the worker receives only the relay
//! URL, never the token. Removing proxy variables therefore removes the only
//! usable route instead of reopening unrestricted NAT.
//!
//! The boundary owns its network, relay, stopped credential loader, private
//! credential volume, transient host staging directory, and proxy. Docker's
//! local copy API moves the files into the volume without a host bind; the
//! loader and host copies are deleted before a worker starts, and only the
//! relay later mounts the volume, read-only.
//! Explicit shutdown verifies teardown. `Drop` repeats bounded best-effort
//! teardown on backend/session errors. Every start also reaps resources whose
//! recorded owner PID + immutable process identity is no longer live, closing
//! the kill-9/crash-recovery gap without touching a live sibling run.

use crate::backend::SessionSpec;
use crate::egress_proxy::{
    EgressDenial, EgressProxy, HTTPS_PROXY_ENV, HTTP_PROXY_ENV, NO_PROXY_ENV, NO_PROXY_VALUE,
};
use crate::error::{EngineError, Result};
use crate::paths::MissionPaths;
use crate::sandbox::SandboxBackend;
use crate::sandbox_container::ContainerRuntime;
use crate::types::SandboxEnforce;
use sha2::{Digest, Sha256};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::time::{Duration, Instant};

#[cfg(any(target_os = "macos", target_os = "linux"))]
const RELAY_HOST: &str = "kranz-egress";
#[cfg(any(target_os = "macos", target_os = "linux"))]
const RELAY_PORT: u16 = 3128;
#[cfg(any(target_os = "macos", target_os = "linux"))]
const RESOURCE_LABEL: &str = "com.kranz.egress-boundary";
const OWNER_PID_LABEL: &str = "com.kranz.owner-pid";
const OWNER_TOKEN_LABEL: &str = "com.kranz.owner-token";
const BOUNDARY_ID_LABEL: &str = "com.kranz.boundary-id";
fn valid_hex_id(id: &str, len: usize) -> bool {
    id.len() == len
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// Both the native and ACP workers use the boundary's network and name.
/// A name is not an ownership receipt for teardown.
pub(crate) fn worker_boundary_label(network: &str, name: Option<&str>) -> Option<String> {
    let id = network.strip_prefix("kranz-egress-")?;
    (valid_hex_id(id, 32) && name?.strip_prefix("kranz-egress-worker-")? == id)
        .then(|| format!("{BOUNDARY_ID_LABEL}={id}"))
}

const CREDENTIAL_DIR_LABEL: &str = "com.kranz.credential-dir";
#[cfg(any(target_os = "macos", target_os = "linux"))]
const COMMAND_TIMEOUT: Duration = Duration::from_secs(30);
#[cfg(any(target_os = "macos", target_os = "linux"))]
const READY_TIMEOUT: Duration = Duration::from_secs(15);

/// Pinned multi-architecture manifest. The relay is trusted enforcement code,
/// not a worker-selected image, so its bytes must not float with a tag.
#[cfg(any(target_os = "macos", target_os = "linux"))]
const RELAY_IMAGE: &str =
    "python@sha256:540c7d91f98ff6880174c40e99067bf5941eb54d818a7a5e094d188b196a934d";

#[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
const RELAY_SCRIPT: &str = r#"import asyncio
import socket
import sys

HOST = sys.argv[1]
PORT = int(sys.argv[2])
AUTHORITY = open(sys.argv[3], "rb").read().strip()
BIND_HOST = socket.gethostbyname("kranz-egress")
MAX_HEAD = 8192
MAX_CONNS = asyncio.Semaphore(64)

async def pump(reader, writer):
    try:
        while True:
            chunk = await reader.read(65536)
            if not chunk:
                break
            writer.write(chunk)
            await writer.drain()
    finally:
        try:
            writer.write_eof()
        except (AttributeError, OSError):
            pass

async def relay(client_reader, client_writer):
    upstream_writer = None
    try:
        async with MAX_CONNS:
            head = await asyncio.wait_for(client_reader.readuntil(b"\r\n\r\n"), 10)
            if len(head) > MAX_HEAD:
                raise ValueError("CONNECT head exceeds 8 KiB")
            upstream_reader, upstream_writer = await asyncio.open_connection(HOST, PORT)
            authenticated = head[:-2] + b"Proxy-Authorization: Bearer " + AUTHORITY + b"\r\n\r\n"
            upstream_writer.write(authenticated)
            await upstream_writer.drain()
            tasks = [
                asyncio.create_task(pump(client_reader, upstream_writer)),
                asyncio.create_task(pump(upstream_reader, client_writer)),
            ]
            await asyncio.gather(*tasks, return_exceptions=True)
    except Exception as exc:
        print(f"relay connection failed: {exc}", file=sys.stderr, flush=True)
    finally:
        if upstream_writer is not None:
            upstream_writer.close()
            await upstream_writer.wait_closed()
        client_writer.close()
        await client_writer.wait_closed()

async def main():
    server = await asyncio.start_server(relay, BIND_HOST, 3128)
    print("READY", flush=True)
    async with server:
        await server.serve_forever()

asyncio.run(main())
"#;

#[derive(Debug)]
#[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
struct ControlOutput {
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

struct ContainerEgressInner {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    client: crate::gate_evaluation::subprocess::DockerEvaluator,
    network: String,
    relay: String,
    loader: String,
    worker: String,
    credential_volume: String,
    credential_dir: PathBuf,
    proxy: Option<EgressProxy>,
    active: bool,
}

/// All resources for one live container egress boundary.
pub struct ContainerEgressBoundary {
    inner: Box<ContainerEgressInner>,
}

impl std::fmt::Debug for ContainerEgressBoundary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContainerEgressBoundary")
            .field("network", &self.inner.network)
            .field("relay", &self.inner.relay)
            .field("loader", &self.inner.loader)
            .field("worker", &self.inner.worker)
            .field("credential_volume", &self.inner.credential_volume)
            .field("credential_dir", &self.inner.credential_dir)
            .finish_non_exhaustive()
    }
}

impl ContainerEgressBoundary {
    /// Provision a fully ready boundary and only then mutate the session spec.
    /// Any setup failure drops the partial boundary and removes its resources.
    pub async fn start(spec: &mut SessionSpec, paths: &MissionPaths) -> Result<Self> {
        let (runtime, allowlist) = {
            let sandbox = spec.sandbox.as_ref().ok_or_else(|| {
                EngineError::Backend("container egress requested without a sandbox".to_string())
            })?;
            if sandbox.backend != SandboxBackend::Container
                || sandbox.inputs.enforce != SandboxEnforce::FsNet
                || sandbox.inputs.egress.is_empty()
            {
                return Err(EngineError::Backend(
                    "container egress boundary requested for an incompatible session".to_string(),
                ));
            }
            let container = sandbox.container.as_ref().ok_or_else(|| {
                EngineError::Backend("container sandbox is missing runtime/image".to_string())
            })?;
            (
                container.runtime,
                crate::sandbox::effective_egress(&sandbox.inputs.egress),
            )
        };
        if runtime != ContainerRuntime::Docker {
            return Err(EngineError::Backend(format!(
                "container per-host egress requires Docker's internal-network boundary; {} is not supported",
                runtime.binary()
            )));
        }

        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = (
                allowlist,
                paths,
                HTTPS_PROXY_ENV,
                HTTP_PROXY_ENV,
                NO_PROXY_ENV,
                NO_PROXY_VALUE,
            );
            Err(EngineError::Backend(
                "container per-host egress is supported only on macOS and Linux".to_string(),
            ))
        }

        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let client = crate::acp_worker::docker_client_for_egress(spec).await?;

            // Older internal-network resolvers could forward DNS through the host
            // despite the missing guest route (CVE-2024-29018). This conservative
            // support floor does not qualify every newer runtime or older backport.
            let version = docker_checked(
                &client,
                &[
                    "version".into(),
                    "--format".into(),
                    "{{.Server.Version}}".into(),
                ],
                "verify internal-network DNS prerequisite",
            )?;
            if !supported_dns_version(&String::from_utf8_lossy(&version.stdout)) {
                return Err(EngineError::Backend(
                    "container egress requires a stable Docker daemon version >= 25.0.5 for internal-network DNS isolation; older, prerelease and unrecognized versions are unsupported".into(),
                ));
            }

            recover_stale_boundaries(&client)?;
            let owner_pid = std::process::id().to_string();
            let owner_identity =
                owner_identity_hash(std::process::id() as i32).ok_or_else(|| {
                    EngineError::Backend(
                        "cannot obtain an immutable process identity for container egress cleanup"
                            .to_string(),
                    )
                })?;

            let id = uuid::Uuid::new_v4().simple().to_string();
            let network = format!("kranz-egress-{id}");
            let relay = format!("kranz-egress-relay-{id}");
            let loader = format!("kranz-egress-loader-{id}");
            let worker = format!("kranz-egress-worker-{id}");
            let credential_volume = format!("kranz-egress-secret-{id}");
            let credential_dir = credential_root()?.join(format!("kranz-container-egress-{id}"));
            let relay_authority = format!(
                "{}{}",
                uuid::Uuid::new_v4().simple(),
                uuid::Uuid::new_v4().simple()
            );
            let proxy = EgressProxy::start_authenticated_bound(
                SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
                allowlist,
                paths.egress_denials_file(),
                relay_authority.clone(),
            )
            .await?;
            let boundary = Self {
                inner: Box::new(ContainerEgressInner {
                    client,
                    network,
                    relay,
                    loader,
                    worker,
                    credential_volume,
                    credential_dir,
                    proxy: Some(proxy),
                    active: true,
                }),
            };

            let labels = [
                (RESOURCE_LABEL, "true".to_string()),
                (OWNER_PID_LABEL, owner_pid),
                (OWNER_TOKEN_LABEL, owner_identity),
                (BOUNDARY_ID_LABEL, id.clone()),
                (
                    CREDENTIAL_DIR_LABEL,
                    boundary.inner.credential_dir.display().to_string(),
                ),
            ];
            let mut create = vec![
                "network".to_string(),
                "create".to_string(),
                "--internal".to_string(),
            ];
            push_labels(&mut create, &labels);
            create.push(boundary.inner.network.clone());
            docker_checked(
                &boundary.inner.client,
                &create,
                "create internal egress network",
            )?;

            let mut create_volume = vec!["volume".to_string(), "create".to_string()];
            push_labels(&mut create_volume, &labels);
            create_volume.push(boundary.inner.credential_volume.clone());
            docker_checked(
                &boundary.inner.client,
                &create_volume,
                "create private relay credential volume",
            )?;

            // Docker can report success for an already existing named
            // volume. Verify its ownership before copying any secret.
            let volume = docker_checked(
                &boundary.inner.client,
                &[
                    "volume".into(),
                    "inspect".into(),
                    "--format".into(),
                    format!("{{{{index .Labels \"{BOUNDARY_ID_LABEL}\"}}}}"),
                    boundary.inner.credential_volume.clone(),
                ],
                "verify credential volume ownership",
            )?;
            if std::str::from_utf8(&volume.stdout).map(str::trim).ok() != Some(id.as_str()) {
                return Err(EngineError::Backend(
                    "container egress credential volume ownership unconfirmed".into(),
                ));
            }

            create_secure_credential_dir(&boundary.inner.credential_dir)?;
            write_private(
                &boundary.inner.credential_dir.join("authority"),
                relay_authority.as_bytes(),
            )?;
            write_private(
                &boundary.inner.credential_dir.join("relay.py"),
                RELAY_SCRIPT.as_bytes(),
            )?;
            let credential_owner = credential_owner(&boundary.inner.credential_dir)?;

            // Attach the private volume to a STOPPED, networkless loader and use
            // Docker's local copy API. No image code runs and the 0700/0600 host
            // source is never bind-mounted, avoiding both user-namespace mapping
            // failures and overlap with an unusually broad worker mount.
            let mut create_loader = vec![
                "create".to_string(),
                "--name".to_string(),
                boundary.inner.loader.clone(),
                "--network".to_string(),
                "none".to_string(),
                "--read-only".to_string(),
                "--user".to_string(),
                credential_owner.clone(),
                "--cap-drop".to_string(),
                "ALL".to_string(),
                "--security-opt".to_string(),
                "no-new-privileges".to_string(),
                "--mount".to_string(),
                format!(
                    "type=volume,src={},dst=/opt/kranz",
                    boundary.inner.credential_volume
                ),
            ];
            push_labels(&mut create_loader, &labels);
            create_loader.extend([
                RELAY_IMAGE.to_string(),
                "sh".to_string(),
                "-c".to_string(),
                "true".to_string(),
            ]);
            let loader_id = created_container_id(docker_checked(
                &boundary.inner.client,
                &create_loader,
                "create stopped credential loader",
            )?)?;
            let credential_source =
                format!("{}/.", canonical_display(&boundary.inner.credential_dir)?);
            let credential_target = format!("{loader_id}:/opt/kranz");
            docker_checked(
                &boundary.inner.client,
                &["cp".to_string(), credential_source, credential_target],
                "copy private enforcement files into the relay volume",
            )?;
            docker_checked(
                &boundary.inner.client,
                &["rm".to_string(), loader_id],
                "remove stopped credential loader before worker spawn",
            )?;
            crate::sandbox_container::remove_owned_tree_nofollow(&boundary.inner.credential_dir)
                .map_err(|error| {
                    EngineError::Backend(format!(
                        "remove copied container egress credentials {} before worker spawn: {error}",
                        boundary.inner.credential_dir.display()
                    ))
                })?;

            // Create the relay stopped so both networks are attached before its
            // listener can accept a worker connection.
            let mut create_relay = vec![
                "create".to_string(),
                "--name".to_string(),
                boundary.inner.relay.clone(),
                "--network".to_string(),
                boundary.inner.network.clone(),
                "--network-alias".to_string(),
                RELAY_HOST.to_string(),
                "--add-host".to_string(),
                "host.docker.internal:host-gateway".to_string(),
                "--read-only".to_string(),
                "--user".to_string(),
                credential_owner,
                "--cap-drop".to_string(),
                "ALL".to_string(),
                "--security-opt".to_string(),
                "no-new-privileges".to_string(),
                "--pids-limit".to_string(),
                "64".to_string(),
                "--memory".to_string(),
                "64m".to_string(),
                "--memory-swap".to_string(),
                "64m".to_string(),
                "--tmpfs".to_string(),
                "/tmp:rw,noexec,nosuid,size=1m".to_string(),
                "-e".to_string(),
                "PYTHONDONTWRITEBYTECODE=1".to_string(),
                "--mount".to_string(),
                format!(
                    "type=volume,src={},dst=/opt/kranz,readonly",
                    boundary.inner.credential_volume
                ),
            ];
            push_labels(&mut create_relay, &labels);
            create_relay.extend([
                RELAY_IMAGE.to_string(),
                "python".to_string(),
                "/opt/kranz/relay.py".to_string(),
                "host.docker.internal".to_string(),
                boundary.proxy_port().to_string(),
                "/opt/kranz/authority".to_string(),
            ]);
            let relay_id = created_container_id(docker_checked(
                &boundary.inner.client,
                &create_relay,
                "create trusted egress relay",
            )?)?;
            if let Err(error) = docker_checked(
                &boundary.inner.client,
                &[
                    "network".to_string(),
                    "connect".to_string(),
                    "bridge".to_string(),
                    relay_id.clone(),
                ],
                "attach trusted egress relay to the external bridge",
            ) {
                let logs = docker_output(
                    &boundary.inner.client,
                    &["logs".to_string(), relay_id.clone()],
                )
                .map(|output| output_text(&output))
                .unwrap_or_else(|log_error| format!("logs unavailable: {log_error}"));
                return Err(EngineError::Backend(format!("{error}; relay logs: {logs}")));
            }
            docker_checked(
                &boundary.inner.client,
                &["start".to_string(), relay_id.clone()],
                "start trusted egress relay",
            )?;
            boundary.wait_ready(&relay_id)?;

            let sandbox = spec.sandbox.as_mut().expect("validated sandbox");
            let container = sandbox
                .container
                .as_mut()
                .expect("validated container spec");
            container.network = Some(boundary.inner.network.clone());
            container.name = Some(boundary.inner.worker.clone());
            let url = format!("http://{RELAY_HOST}:{RELAY_PORT}");
            spec.env.insert(HTTPS_PROXY_ENV.to_string(), url.clone());
            spec.env.insert(HTTP_PROXY_ENV.to_string(), url);
            spec.env
                .insert(NO_PROXY_ENV.to_string(), NO_PROXY_VALUE.to_string());

            Ok(boundary)
        }
    }

    pub fn proxy_port(&self) -> u16 {
        self.inner.proxy.as_ref().expect("live proxy").port()
    }

    /// Stop the authenticated proxy and verify that every Docker/filesystem
    /// resource has gone away. A cleanup failure fails the run visibly; Drop
    /// retries once more as a best-effort fallback.
    pub async fn shutdown(self) -> Result<Vec<EgressDenial>> {
        Ok(self.shutdown_with_counts().await?.0)
    }

    pub(crate) async fn shutdown_with_counts(mut self) -> Result<(Vec<EgressDenial>, u64)> {
        let denials = match self.inner.proxy.take() {
            Some(proxy) => proxy.shutdown_with_counts().await,
            None => (Vec::new(), 0),
        };
        self.cleanup_resources()?;
        self.inner.active = false;
        Ok(denials)
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn wait_ready(&self, relay_id: &str) -> Result<()> {
        let start = Instant::now();
        while start.elapsed() < READY_TIMEOUT {
            let output = docker_output(
                &self.inner.client,
                &["logs".to_string(), relay_id.to_string()],
            )?;
            if output.code == Some(0)
                && String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .any(|line| line.trim() == "READY")
            {
                return Ok(());
            }
            let state = docker_output(
                &self.inner.client,
                &[
                    "inspect".to_string(),
                    "--format".to_string(),
                    "{{.State.Running}}".to_string(),
                    relay_id.to_string(),
                ],
            )?;
            if state.code != Some(0) || String::from_utf8_lossy(&state.stdout).trim() != "true" {
                return Err(EngineError::Backend(format!(
                    "trusted container egress relay {} exited before readiness: {}",
                    self.inner.relay,
                    output_text(&output)
                )));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(EngineError::Backend(format!(
            "trusted container egress relay {} did not become ready within {}s",
            self.inner.relay,
            READY_TIMEOUT.as_secs()
        )))
    }

    fn cleanup_resources(&mut self) -> Result<()> {
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            Ok(())
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let mut failures = Vec::new();
            let id = self
                .inner
                .network
                .strip_prefix("kranz-egress-")
                .unwrap_or_default();
            if let Err(error) =
                remove_owned_resources(id, |args| docker_output(&self.inner.client, args))
            {
                failures.push(error.to_string());
            }
            if let Err(error) =
                crate::sandbox_container::remove_owned_tree_nofollow(&self.inner.credential_dir)
            {
                failures.push(format!(
                    "remove credential dir {}: {error}",
                    self.inner.credential_dir.display()
                ));
            }
            if failures.is_empty() {
                Ok(())
            } else {
                Err(EngineError::Backend(format!(
                    "container egress teardown incomplete: {}",
                    failures.join("; ")
                )))
            }
        }
    }

    #[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
    fn resource_names(&self) -> (&str, &str, &str, &str, &str, &Path) {
        (
            &self.inner.network,
            &self.inner.relay,
            &self.inner.loader,
            &self.inner.worker,
            &self.inner.credential_volume,
            &self.inner.credential_dir,
        )
    }
}

#[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
fn supported_dns_version(value: &str) -> bool {
    let fields: Vec<_> = value.trim().split('.').collect();
    if fields.len() != 3
        || fields
            .iter()
            .any(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let parsed: Option<Vec<u32>> = fields.into_iter().map(|s| s.parse().ok()).collect();
    parsed.is_some_and(|v| (v[0], v[1], v[2]) >= (25, 0, 5))
}

impl Drop for ContainerEgressBoundary {
    fn drop(&mut self) {
        if !self.inner.active {
            return;
        }
        self.inner.proxy.take();
        if let Err(error) = self.cleanup_resources() {
            tracing::warn!(error = %error, "best-effort container egress teardown incomplete");
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn push_labels(args: &mut Vec<String>, labels: &[(&str, String)]) {
    for (key, value) in labels {
        args.push("--label".to_string());
        args.push(format!("{key}={value}"));
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn create_secure_credential_dir(path: &Path) -> Result<()> {
    let root = credential_root()?;
    std::fs::create_dir_all(&root).map_err(|error| {
        EngineError::Backend(format!(
            "create container egress credential root {}: {error}",
            root.display()
        ))
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700))?;
    }
    std::fs::create_dir(path).map_err(|error| {
        EngineError::Backend(format!(
            "create container egress credential dir {}: {error}",
            path.display()
        ))
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn credential_root() -> Result<PathBuf> {
    let home = std::env::var_os("HOME").ok_or_else(|| {
        EngineError::Backend(
            "HOME is required for the container egress credential root".to_string(),
        )
    })?;
    Ok(PathBuf::from(home).join(".kranz").join("container-egress"))
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|error| {
        EngineError::Backend(format!("create private file {}: {error}", path.display()))
    })?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn canonical_display(path: &Path) -> Result<String> {
    path.canonicalize()
        .map(|path| path.display().to_string())
        .map_err(|error| EngineError::Backend(format!("canonicalize {}: {error}", path.display())))
}

#[cfg(unix)]
fn credential_owner(path: &Path) -> Result<String> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::metadata(path).map_err(|error| {
        EngineError::Backend(format!(
            "inspect container egress credential owner {}: {error}",
            path.display()
        ))
    })?;
    Ok(format!("{}:{}", metadata.uid(), metadata.gid()))
}

#[cfg(not(unix))]
fn credential_owner(_path: &Path) -> Result<String> {
    Err(EngineError::Backend(
        "container per-host egress requires a Unix credential owner mapping".to_string(),
    ))
}

/// The `--user <uid>:<gid>` a worker or gate container runs as: the OWNER of
/// the path it bind-mounts read-write, derived by exactly the same
/// [`credential_owner`] the relay applies to its credential dir (2026-09-01
/// adversarial audit, MED-2 — the worker container got none of the relay's
/// hardening). `None` off unix, and `None` when the path cannot be stat'd:
/// the argv builder is infallible by design, and a missing `--user` leaves
/// the pre-audit posture rather than failing a mission on a stat.
pub(crate) fn mount_owner(path: &Path) -> Option<String> {
    credential_owner(path).ok()
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn docker_output(
    client: &crate::gate_evaluation::subprocess::DockerEvaluator,
    args: &[String],
) -> Result<ControlOutput> {
    let out = client
        .control_blocking(args, COMMAND_TIMEOUT)
        .map_err(|err| {
            EngineError::Backend(format!(
                "{} {} failed to spawn or timed out: {err}",
                client.program().display(),
                args.join(" ")
            ))
        })?;
    Ok(ControlOutput {
        code: out.code,
        stdout: out.stdout,
        stderr: out.stderr,
    })
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn docker_checked(
    client: &crate::gate_evaluation::subprocess::DockerEvaluator,
    args: &[String],
    action: &str,
) -> Result<ControlOutput> {
    let output = docker_output(client, args)?;
    if output.code == Some(0) {
        Ok(output)
    } else {
        Err(EngineError::Backend(format!(
            "failed to {action}: {}",
            output_text(&output)
        )))
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn created_container_id(output: ControlOutput) -> Result<String> {
    let id = std::str::from_utf8(&output.stdout)
        .unwrap_or_default()
        .trim();
    if !valid_hex_id(id, 64) {
        return Err(EngineError::Backend(
            "invalid container creation receipt".into(),
        ));
    }
    Ok(id.to_owned())
}

/// Resolve the boundary's private label, verify the expected resource names
/// and use immutable full IDs wherever Docker exposes them. A same-name
/// replacement without the label never becomes a removal target. Keep the
/// network (the recovery ledger) until containers and volume are gone.
#[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
fn remove_owned_resources(
    id: &str,
    mut docker: impl FnMut(&[String]) -> Result<ControlOutput>,
) -> Result<()> {
    let invalid =
        || EngineError::Backend("container egress ownership or cleanup unconfirmed".into());
    if !valid_hex_id(id, 32) {
        return Err(invalid());
    }
    for kind in ["container", "volume", "network"] {
        let mut list = vec![
            kind.to_owned(),
            "ls".into(),
            "--filter".into(),
            format!("label={BOUNDARY_ID_LABEL}={id}"),
            "--format".into(),
        ];
        match kind {
            "container" => list.extend([
                "{{.ID}}|{{.Names}}".into(),
                "--all".into(),
                "--no-trunc".into(),
            ]),
            "network" => list.extend(["{{.ID}}|{{.Name}}".into(), "--no-trunc".into()]),
            _ => list.push("{{.Name}}".into()),
        }
        let inventory = docker(&list)?;
        if inventory.code != Some(0) {
            return Err(invalid());
        }
        let rows = std::str::from_utf8(&inventory.stdout).map_err(|_| invalid())?;
        if rows.trim().is_empty() {
            continue;
        }
        let mut targets = Vec::new();
        for row in rows.lines() {
            let (target, name) = if kind == "volume" {
                (row, row)
            } else {
                let (target, name) = row.split_once('|').ok_or_else(invalid)?;
                if !valid_hex_id(target, 64) {
                    return Err(invalid());
                }
                (target, name)
            };
            let owned = match kind {
                "container" => ["worker", "relay", "loader"]
                    .iter()
                    .any(|role| name == format!("kranz-egress-{role}-{id}")),
                "network" => name == format!("kranz-egress-{id}"),
                _ => name == format!("kranz-egress-secret-{id}"),
            };
            if !owned {
                return Err(invalid());
            }
            targets.push(target.to_owned());
        }
        let mut remove = if kind == "container" {
            vec!["rm".into(), "--force".into()]
        } else {
            vec![kind.to_owned(), "rm".into()]
        };
        remove.extend(targets);
        // A concurrent reaper or auto-removal may win. Only a successful
        // empty inventory confirms absence, regardless of the removal code.
        docker(&remove)?;
        let remaining = docker(&list)?;
        if remaining.code != Some(0) || !remaining.stdout.iter().all(u8::is_ascii_whitespace) {
            return Err(invalid());
        }
    }
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn output_text(output: &ControlOutput) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let text = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    crate::command_exec::last_chars_local(text.trim(), 1200)
}

#[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
pub(crate) fn owner_identity_hash(pid: i32) -> Option<String> {
    crate::event_log::process_identity_token(pid).map(|identity| {
        let digest = Sha256::digest(identity.as_bytes());
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    })
}

// A sibling can remove its network after the recovery inventory is taken.
// Only a successful fresh inventory can turn an inspection error into absence;
// other daemon failures must still prevent a new boundary from starting.
#[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
fn inspect_recovery_network(
    network: &str,
    mut docker: impl FnMut(&[String], &str) -> Result<ControlOutput>,
) -> Result<Option<ControlOutput>> {
    if network.len() != 64 || !network.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(EngineError::Backend(
            "invalid container network identity".to_string(),
        ));
    }
    let inspect = docker(
        &[
            "network".to_string(),
            "inspect".to_string(),
            "--format".to_string(),
            format!(
                "{{{{index .Labels \"{OWNER_PID_LABEL}\"}}}}|{{{{index .Labels \"{OWNER_TOKEN_LABEL}\"}}}}|{{{{index .Labels \"{BOUNDARY_ID_LABEL}\"}}}}|{{{{index .Labels \"{CREDENTIAL_DIR_LABEL}\"}}}}"
            ),
            network.to_string(),
        ],
        "inspect container egress owner",
    );
    match inspect {
        Ok(output) => Ok(Some(output)),
        Err(error) => {
            let list = docker(
                &[
                    "network".to_string(),
                    "ls".to_string(),
                    "--no-trunc".to_string(),
                    "--format".to_string(),
                    "{{.ID}}".to_string(),
                ],
                "confirm container egress network absence",
            )?;
            let inventory = std::str::from_utf8(&list.stdout).map_err(|_| {
                EngineError::Backend("invalid container network inventory".to_string())
            })?;
            let ids: Vec<_> = inventory.lines().map(str::trim).collect();
            if ids
                .iter()
                .any(|id| id.len() != 64 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()))
            {
                return Err(EngineError::Backend(
                    "invalid container network inventory".to_string(),
                ));
            }
            if ids.contains(&network) {
                Err(error)
            } else {
                Ok(None)
            }
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn recover_stale_boundaries(
    client: &crate::gate_evaluation::subprocess::DockerEvaluator,
) -> Result<()> {
    let list = docker_checked(
        client,
        &[
            "network".to_string(),
            "ls".to_string(),
            "--filter".to_string(),
            format!("label={RESOURCE_LABEL}=true"),
            "--format".to_string(),
            "{{.ID}}".to_string(),
            "--no-trunc".to_string(),
        ],
        "list stale container egress networks",
    )?;
    for network in String::from_utf8_lossy(&list.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let Some(inspect) =
            inspect_recovery_network(network, |args, action| docker_checked(client, args, action))?
        else {
            continue;
        };
        let fields = String::from_utf8_lossy(&inspect.stdout);
        let mut fields = fields.trim().splitn(4, '|');
        let pid = fields.next().and_then(|value| value.parse::<i32>().ok());
        let recorded_identity = fields.next().unwrap_or_default();
        let id = fields.next().unwrap_or_default();
        let credential_dir = fields.next().unwrap_or_default();
        let live = pid
            .and_then(owner_identity_hash)
            .is_some_and(|current| current == recorded_identity);
        if live {
            continue;
        }
        remove_owned_resources(id, |args| docker_output(client, args))?;
        remove_recovered_credential_dir(credential_dir, id)?;
    }
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn remove_recovered_credential_dir(raw: &str, id: &str) -> Result<()> {
    if raw.is_empty() {
        return Ok(());
    }
    let path = PathBuf::from(raw);
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let root_path = credential_root()?;
    let root = match root_path.canonicalize() {
        Ok(root) => root,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if std::fs::symlink_metadata(&path).is_err() {
                return Ok(());
            }
            return Err(EngineError::Backend(format!(
                "refusing to remove recovered credential path {raw:?} while credential root is absent"
            )));
        }
        Err(error) => return Err(EngineError::Io(error)),
    };
    let parent = path
        .parent()
        .and_then(|parent| parent.canonicalize().ok())
        .unwrap_or_default();
    if parent != root || file_name != format!("kranz-container-egress-{id}") {
        return Err(EngineError::Backend(format!(
            "refusing to remove malformed recovered credential path {raw:?}"
        )));
    }
    crate::sandbox_container::remove_owned_tree_nofollow(&path).map_err(|error| {
        EngineError::Backend(format!(
            "remove recovered credential dir {}: {error}",
            path.display()
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_egress_dns_floor_excludes_unqualified_daemons() {
        for version in ["25.0.5", "25.0.6\n", "26.0.0", "29.7.1"] {
            assert!(supported_dns_version(version), "{version}");
        }
        for version in [
            "",
            "24.0.9",
            "25.0.4",
            "23.0.11",
            "26.0.0-rc1",
            "29.1.0+vendor",
            "29.1",
            "29.1.0.1",
            "999999999999999999.0.1",
        ] {
            assert!(!supported_dns_version(version), "{version}");
        }
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    use crate::backend::{PromptMode, SessionSpec};
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    use crate::sandbox::{ResolvedSandbox, SandboxInputs};
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    use std::collections::HashMap;

    fn successful_output(stdout: &[u8]) -> ControlOutput {
        ControlOutput {
            code: Some(0),
            stdout: stdout.to_vec(),
            stderr: Vec::new(),
        }
    }

    #[test]
    fn boundary_cleanup_only_targets_confirmed_resource_ids() {
        let id = "a".repeat(32);
        let worker = "b".repeat(64);
        let network = "c".repeat(64);
        let mut removed = Vec::new();
        remove_owned_resources(&id, |args| {
            if args[1] != "ls" {
                removed.push(args.to_vec());
                return Ok(successful_output(b""));
            }
            assert!(args.contains(&format!("label={BOUNDARY_ID_LABEL}={id}")));
            let row = match (args[0].as_str(), removed.len()) {
                ("container", 0) => format!("{worker}|kranz-egress-worker-{id}\n"),
                ("volume", 1) => format!("kranz-egress-secret-{id}\n"),
                ("network", 2) => format!("{network}|kranz-egress-{id}\n"),
                _ => String::new(),
            };
            Ok(successful_output(row.as_bytes()))
        })
        .unwrap();
        assert_eq!(removed.len(), 3);
        assert_eq!(removed[0], ["rm", "--force", &worker]);
        assert_eq!(
            removed[1],
            ["volume", "rm", &format!("kranz-egress-secret-{id}")]
        );
        assert_eq!(removed[2], ["network", "rm", &network]);
    }

    #[test]
    fn boundary_cleanup_refuses_unknown_or_unconfirmed_resources() {
        let id = "a".repeat(32);
        for row in [
            format!("short|kranz-egress-worker-{id}"),
            format!("{}|unrelated", "a".repeat(64)),
        ] {
            assert!(remove_owned_resources(&id, |args| {
                assert_eq!(args[1], "ls", "a malformed receipt must never reach rm");
                Ok(successful_output(row.as_bytes()))
            })
            .is_err());
        }
        let mut attempts = 0;
        let retained = format!("{}|kranz-egress-relay-{id}", "b".repeat(64));
        assert!(remove_owned_resources(&id, |args| {
            if args[0] == "rm" {
                attempts += 1;
                Ok(successful_output(b""))
            } else {
                Ok(successful_output(retained.as_bytes()))
            }
        })
        .is_err());
        assert_eq!(attempts, 1);

        // A same-name replacement lacks our private label. It never
        // appears in the filtered inventory, so there is nothing to remove.
        remove_owned_resources(&id, |args| {
            assert_eq!(args[1], "ls");
            assert!(args.contains(&format!("label={BOUNDARY_ID_LABEL}={id}")));
            Ok(successful_output(b""))
        })
        .unwrap();
    }

    #[test]
    fn recovery_skips_only_a_confirmed_disappeared_network() {
        let network = "a".repeat(64);
        let other = "b".repeat(64);
        let mut calls = 0;
        let result = inspect_recovery_network(&network, |args, _| {
            calls += 1;
            if calls == 1 {
                assert_eq!(&args[..2], ["network", "inspect"]);
                assert_eq!(args.last().unwrap(), &network);
                return Err(EngineError::Backend("inspection failed".into()));
            }
            // No label filter: an inspection failure cannot be hidden by a
            // network that still exists but no longer matches that filter.
            assert_eq!(args, ["network", "ls", "--no-trunc", "--format", "{{.ID}}"]);
            Ok(successful_output(format!("{other}\n").as_bytes()))
        })
        .unwrap();
        assert!(result.is_none());
        assert_eq!(calls, 2);
    }

    #[test]
    fn recovery_keeps_inspection_failure_when_network_still_exists() {
        let network = "a".repeat(64);
        let mut calls = 0;
        let error = inspect_recovery_network(&network, |_, _| {
            calls += 1;
            if calls == 1 {
                Err(EngineError::Backend("inspection unavailable".into()))
            } else {
                Ok(successful_output(format!("{network}\n").as_bytes()))
            }
        })
        .unwrap_err();
        assert!(error.to_string().contains("inspection unavailable"));
        assert_eq!(calls, 2);
    }

    #[test]
    fn recovery_rejects_unconfirmed_or_malformed_network_absence() {
        for inventory in [None, Some(b"truncated-id\n".as_slice()), Some(b"\xff")] {
            let mut calls = 0;
            let error = inspect_recovery_network(&"a".repeat(64), |_, _| {
                calls += 1;
                if calls == 1 {
                    Err(EngineError::Backend("inspection unavailable".into()))
                } else if let Some(stdout) = inventory {
                    Ok(successful_output(stdout))
                } else {
                    Err(EngineError::Backend("inventory unavailable".into()))
                }
            })
            .unwrap_err();
            assert!(
                error.to_string().contains(if inventory.is_some() {
                    "invalid container network inventory"
                } else {
                    "inventory unavailable"
                }),
                "{error}"
            );
            assert_eq!(calls, 2);
        }
    }

    #[test]
    fn recovery_rejects_a_name_or_truncated_network_identity() {
        for id in ["kranz-egress-reused-name", "abcdef012345", ""] {
            let error = inspect_recovery_network(id, |_, _| {
                panic!("invalid inventory identity must not reach Docker")
            })
            .unwrap_err();
            assert!(error
                .to_string()
                .contains("invalid container network identity"));
        }
    }

    #[test]
    fn recovery_preserves_successful_owner_inspection() {
        let mut calls = 0;
        let output = inspect_recovery_network(&"a".repeat(64), |_, _| {
            calls += 1;
            Ok(successful_output(b"owner-labels"))
        })
        .unwrap()
        .unwrap();
        assert_eq!(output.stdout, b"owner-labels");
        assert_eq!(calls, 1);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn session_spec(root: &Path, allowed_port: u16) -> SessionSpec {
        SessionSpec {
            cwd: root.to_path_buf(),
            prompt: PromptMode::SingleShot("test".to_string()),
            append_system_prompt: None,
            model: "mock".to_string(),
            effort: "medium".to_string(),
            session_id: "container-egress-live-proof".to_string(),
            resume: None,
            permission_mode: None,
            allowed_tools: Vec::new(),
            disallowed_tools: Vec::new(),
            tools: Vec::new(),
            writable: true,
            settings_json: None,
            json_schema: None,
            max_budget_usd: None,
            max_turns: None,
            env: HashMap::new(),
            sandbox: Some(ResolvedSandbox {
                seatbelt_proxy_port: None,
                backend: SandboxBackend::Container,
                inputs: SandboxInputs {
                    enforce: SandboxEnforce::FsNet,
                    session_cwd: root.to_path_buf(),
                    mission_dir: root.to_path_buf(),
                    tmpdir: root.to_path_buf(),
                    extra_write: Vec::new(),
                    egress: vec![format!("127.0.0.1:{allowed_port}")],
                    validator_read_deny_roots: Vec::new(),
                },
                container: Some(crate::sandbox_container::ContainerSpec {
                    runtime: ContainerRuntime::Docker,
                    image: crate::sandbox_container::DEFAULT_IMAGE.to_string(),
                    network: None,
                    name: None,
                }),
            }),
            hook_status: None,
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn test_docker_client() -> Result<crate::gate_evaluation::subprocess::DockerEvaluator> {
        let dummy = SandboxInputs {
            enforce: SandboxEnforce::FsNet,
            session_cwd: PathBuf::from("/nonexistent-kranz-egress-test-cwd"),
            mission_dir: PathBuf::from("/nonexistent-kranz-egress-test-mission"),
            tmpdir: PathBuf::from("/nonexistent-kranz-egress-test-tmp"),
            extra_write: Vec::new(),
            egress: Vec::new(),
            validator_read_deny_roots: Vec::new(),
        };
        let docker = crate::acp_container::trusted_control_program(&dummy, "docker")?;
        crate::gate_evaluation::subprocess::DockerEvaluator::new(&docker)
            .map_err(EngineError::Backend)
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn docker_available() -> bool {
        crate::sandbox_container::detect() == Some(ContainerRuntime::Docker)
            && test_docker_client()
                .and_then(|client| docker_output(&client, &["info".to_string()]))
                .is_ok_and(|output| output.code == Some(0))
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn inspect_exists(
        client: &crate::gate_evaluation::subprocess::DockerEvaluator,
        kind: &str,
        name: &str,
    ) -> bool {
        docker_output(
            client,
            &[kind.to_string(), "inspect".to_string(), name.to_string()],
        )
        .is_ok_and(|output| output.code == Some(0))
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    async fn prove_direct_socket_denial(
        cwd: &Path,
        network: &str,
    ) -> std::result::Result<(), String> {
        use crate::command_exec::run_bounded_argv;
        use crate::sandbox_container::denial_test::{remove_owned, run_observed, AccessProbe};
        let runtime = ContainerRuntime::Docker;
        let env = runtime.client_env();
        let owner = uuid::Uuid::new_v4().simple().to_string();
        let label = format!("io.kranz.denial-test={owner}");
        println!("KRANZ_SOCKET_TARGET_OWNER={label}");
        let proof = async {
            let (code, output) = run_bounded_argv(
                cwd,
                Path::new(runtime.binary()),
                &[
                    "run".into(),
                    "--detach".into(),
                    "--rm".into(),
                    "--label".into(),
                    label.clone(),
                    "--network".into(),
                    "bridge".into(),
                    RELAY_IMAGE.into(),
                    "python".into(),
                    "-u".into(),
                    "-c".into(),
                    include_str!("sandbox_container/socket_probe.py").into(),
                    "serve".into(),
                ],
                COMMAND_TIMEOUT,
                &env,
                None,
            )
            .await;
            let target_id = output.trim();
            if code != Some(0)
                || target_id.len() != 64
                || !target_id.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(format!(
                    "target did not start with a full ID: {code:?}: {output}"
                ));
            }
            let deadline = Instant::now() + READY_TIMEOUT;
            loop {
                let (code, logs) = run_bounded_argv(
                    cwd,
                    Path::new(runtime.binary()),
                    &["logs".into(), target_id.into()],
                    Duration::from_secs(5),
                    &env,
                    None,
                )
                .await;
                if code == Some(0) && logs.lines().any(|line| line == "SOCKET-TARGET-READY") {
                    break;
                }
                if code != Some(0) || Instant::now() >= deadline {
                    return Err(format!("target never became ready: {code:?}: {logs}"));
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let (code, address) = run_bounded_argv(
                cwd,
                Path::new(runtime.binary()),
                &[
                    "inspect".into(),
                    "--format".into(),
                    "{{.NetworkSettings.Networks.bridge.IPAddress}}".into(),
                    target_id.into(),
                ],
                COMMAND_TIMEOUT,
                &env,
                None,
            )
            .await;
            if code != Some(0) || address.parse::<std::net::Ipv4Addr>().is_err() {
                return Err(format!("target address was not established: {address}"));
            }
            // The same pinned interpreter and socket operation bracket the
            // denied attempt with successful reads from the exact same target.
            for (name, mode, net) in [
                ("socket-before", "allowed", "bridge"),
                ("socket-bypass", "denied", network),
                ("socket-after", "allowed", "bridge"),
            ] {
                let probe = AccessProbe::new(cwd, name);
                let mut args = vec![
                    "run".into(),
                    "--rm".into(),
                    "--network".into(),
                    net.into(),
                    "--volume".into(),
                    format!("{}:{}", cwd.display(), cwd.display()),
                    RELAY_IMAGE.into(),
                ];
                args.extend(probe.socket_args(mode, &address));
                let (code, output, cleaned) =
                    run_observed(cwd, runtime, args, COMMAND_TIMEOUT).await;
                if !probe.proved(code, &output, cleaned) {
                    return Err(format!("{name} proof failed: {code:?}: {output}"));
                }
                println!("{output}");
            }
            Ok(())
        }
        .await;
        // Cleanup runs before the caller asserts, including launch/inspection
        // failures. Only full IDs with this owner label may be removed.
        let cleanup = remove_owned(cwd, runtime, &env, &owner).await;
        cleanup?;
        proof?;
        println!("KRANZ_SOCKET_DENIAL_PROVEN: guest started; route denied; target live before and after; owned cleanup confirmed");
        Ok(())
    }

    /// Linux live proof for the ticket contract: the allowed CONNECT tunnels,
    /// a denied CONNECT yields this run's structured record, removing proxy
    /// variables cannot recover a direct route, and explicit + Drop teardown
    /// remove the network, relay, and credential. CI invokes this exact
    /// ignored test with an anti-vacuity assertion.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "requires a live Docker daemon and pulled pinned relay image"]
    async fn container_per_host_egress_live_proof() {
        assert!(
            docker_available(),
            "Docker daemon unavailable for required live proof"
        );
        let client = test_docker_client().unwrap();
        docker_checked(
            &client,
            &["pull".to_string(), RELAY_IMAGE.to_string()],
            "pull pinned relay image",
        )
        .unwrap();
        docker_checked(
            &client,
            &[
                "pull".to_string(),
                crate::sandbox_container::DEFAULT_IMAGE.to_string(),
            ],
            "pull worker proof image",
        )
        .unwrap();

        // Replay the list/inspect race without timing: the inventoried ID
        // disappears and its name is reused before recovery inspects it.
        let raced_name = format!("kranz-egress-race-{}", uuid::Uuid::new_v4().simple());
        let create_network = || {
            let output = docker_checked(
                &client,
                &["network".into(), "create".into(), raced_name.clone()],
                "create recovery race network",
            )
            .unwrap();
            String::from_utf8(output.stdout).unwrap().trim().to_string()
        };
        let vanished_id = create_network();
        docker_checked(
            &client,
            &["network".into(), "rm".into(), vanished_id.clone()],
            "remove inventoried recovery network",
        )
        .unwrap();
        let replacement_id = create_network();
        assert_ne!(vanished_id, replacement_id);
        assert!(inspect_recovery_network(&vanished_id, |args, action| {
            docker_checked(&client, args, action)
        })
        .unwrap()
        .is_none());
        assert!(inspect_recovery_network(&replacement_id, |args, action| {
            docker_checked(&client, args, action)
        })
        .unwrap()
        .is_some());
        docker_checked(
            &client,
            &["network".into(), "rm".into(), replacement_id],
            "remove replacement recovery network",
        )
        .unwrap();

        let allowed = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let allowed_port = allowed.local_addr().unwrap().port();
        let allowed_task = tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            for _ in 0..1 {
                let (mut stream, _) = allowed.accept().await.unwrap();
                let mut request = [0_u8; 4];
                stream.read_exact(&mut request).await.unwrap();
                assert_eq!(&request, b"ping");
                stream.write_all(b"pong").await.unwrap();
            }
        });

        let root = tempfile::tempdir().unwrap();
        let paths = MissionPaths::new(root.path(), "m-container-egress-proof");
        let mut spec = session_spec(root.path(), allowed_port);
        let boundary = ContainerEgressBoundary::start(&mut spec, &paths)
            .await
            .unwrap();
        let (network, relay, loader, worker, credential_volume, credential_dir) =
            boundary.resource_names();
        let network = network.to_string();
        let relay = relay.to_string();
        let loader = loader.to_string();
        let worker = worker.to_string();
        let credential_volume = credential_volume.to_string();
        let credential_dir = credential_dir.to_path_buf();
        assert!(
            !credential_dir.exists(),
            "host credential copies must be gone before any worker starts"
        );

        let allowed_request = format!(
            "printf 'CONNECT 127.0.0.1:{allowed_port} HTTP/1.1\\r\\nHost: 127.0.0.1:{allowed_port}\\r\\n\\r\\nping' | nc -w 5 {RELAY_HOST} {RELAY_PORT}"
        );
        let allowed_output = docker_checked(
            &client,
            &[
                "run".to_string(),
                "--rm".to_string(),
                "--network".to_string(),
                network.clone(),
                crate::sandbox_container::DEFAULT_IMAGE.to_string(),
                "sh".to_string(),
                "-c".to_string(),
                allowed_request,
            ],
            "run allowed CONNECT through relay",
        )
        .unwrap();
        let allowed_text = String::from_utf8_lossy(&allowed_output.stdout);
        assert!(
            allowed_text.contains("200 Connection Established"),
            "{allowed_text}"
        );
        assert!(allowed_text.contains("pong"), "{allowed_text}");
        // The relay binds exclusively to its owned internal network interface
        // (resolved from `kranz-egress`), so an unrelated peer on the default
        // `bridge` network cannot connect to the relay's bridge IP.
        let relay_ip = docker_checked(
            &client,
            &[
                "inspect".into(),
                "--format".into(),
                "{{.NetworkSettings.Networks.bridge.IPAddress}}".into(),
                relay.clone(),
            ],
            "inspect relay bridge interface",
        )
        .unwrap();
        let relay_ip = String::from_utf8(relay_ip.stdout)
            .unwrap()
            .trim()
            .to_string();
        let bridge_probe = docker_checked(
            &client,
            &[
                "run".into(),
                "--rm".into(),
                "--network".into(),
                "bridge".into(),
                crate::sandbox_container::DEFAULT_IMAGE.into(),
                "sh".into(),
                "-c".into(),
                format!(
                    "if printf 'CONNECT 127.0.0.1:{allowed_port} HTTP/1.1\\r\\nHost: 127.0.0.1:{allowed_port}\\r\\n\\r\\nping' | nc -w 5 {relay_ip} {RELAY_PORT}; then exit 9; fi; printf 'RELAY-ISOLATED: default bridge peer refused\\n'"
                ),
            ],
            "prove default-bridge peer cannot reach relay listener",
        )
        .unwrap();
        let bridge_text = String::from_utf8_lossy(&bridge_probe.stdout);
        assert!(
            bridge_text.contains("RELAY-ISOLATED: default bridge peer refused")
                && !bridge_text.contains("200 Connection Established")
                && !bridge_text.contains("pong"),
            "{bridge_text}"
        );
        println!(
            "RELAY-ISOLATED: default bridge peer connection to {relay_ip}:{RELAY_PORT} refused"
        );
        allowed_task.await.unwrap();

        let dns_control = docker_checked(
            &client,
            &[
                "run".into(),
                "--rm".into(),
                "--network".into(),
                "bridge".into(),
                RELAY_IMAGE.into(),
                "python".into(),
                "-c".into(),
                "import socket; socket.getaddrinfo('example.com',443); print('DNS-POSITIVE')"
                    .into(),
            ],
            "prove external DNS works on the ordinary bridge",
        )
        .unwrap();
        assert!(String::from_utf8_lossy(&dns_control.stdout).contains("DNS-POSITIVE"));
        let dns_denial = docker_checked(&client,
            &["run".into(), "--rm".into(), "--network".into(), network.clone(), RELAY_IMAGE.into(),
                "python".into(), "-c".into(), "import socket\ntry:\n socket.getaddrinfo('example.com',443)\nexcept socket.gaierror:\n print('DNS-DENIED')\nelse:\n raise SystemExit('external DNS unexpectedly resolved')".into()],
            "prove internal-network resolver refuses external DNS").unwrap();
        assert!(String::from_utf8_lossy(&dns_denial.stdout).contains("DNS-DENIED"));
        println!(
            "DNS-BOUNDARY: external lookup succeeds on bridge and fails on internal-only network"
        );

        let denied_output = docker_checked(
            &client,
            &[
                "run".to_string(),
                "--rm".to_string(),
                "--network".to_string(),
                network.clone(),
                crate::sandbox_container::DEFAULT_IMAGE.to_string(),
                "sh".to_string(),
                "-c".to_string(),
                format!(
                    "printf 'CONNECT denied.invalid:443 HTTP/1.1\\r\\nHost: denied.invalid:443\\r\\n\\r\\n' | nc -w 5 {RELAY_HOST} {RELAY_PORT}"
                ),
            ],
            "run denied CONNECT through relay",
        )
        .unwrap();
        assert!(
            String::from_utf8_lossy(&denied_output.stdout).contains("403 Forbidden"),
            "{}",
            String::from_utf8_lossy(&denied_output.stdout)
        );

        #[cfg(any(target_os = "macos", target_os = "linux"))]
        prove_direct_socket_denial(root.path(), &network)
            .await
            .unwrap();

        let denials = boundary.shutdown().await.unwrap();
        assert_eq!(
            denials,
            vec![EgressDenial {
                host: "denied.invalid".to_string(),
                port: 443,
            }]
        );
        assert!(!inspect_exists(&client, "network", &network));
        assert!(!inspect_exists(&client, "container", &relay));
        assert!(!inspect_exists(&client, "container", &loader));
        assert!(!inspect_exists(&client, "container", &worker));
        assert!(!inspect_exists(&client, "volume", &credential_volume));
        assert!(!credential_dir.exists());

        // Dropping without explicit shutdown models backend failure, timeout,
        // and cancellation error paths; the same owned resources disappear.
        let mut dropped_spec = session_spec(root.path(), allowed_port);
        let dropped = ContainerEgressBoundary::start(&mut dropped_spec, &paths)
            .await
            .unwrap();
        let (
            dropped_network,
            dropped_relay,
            dropped_loader,
            dropped_worker,
            dropped_volume,
            dropped_dir,
        ) = dropped.resource_names();
        let dropped_network = dropped_network.to_string();
        let dropped_relay = dropped_relay.to_string();
        let dropped_loader = dropped_loader.to_string();
        let dropped_worker = dropped_worker.to_string();
        let dropped_volume = dropped_volume.to_string();
        let dropped_dir = dropped_dir.to_path_buf();
        docker_checked(
            &client,
            &[
                "run".to_string(),
                "-d".to_string(),
                "--rm".to_string(),
                "--name".to_string(),
                dropped_worker.clone(),
                "--label".to_string(),
                worker_boundary_label(&dropped_network, Some(&dropped_worker)).unwrap(),
                "--network".to_string(),
                dropped_network.clone(),
                crate::sandbox_container::DEFAULT_IMAGE.to_string(),
                "sleep".to_string(),
                "600".to_string(),
            ],
            "seed daemon-owned worker for timeout teardown",
        )
        .unwrap();
        drop(dropped);
        assert!(!inspect_exists(&client, "network", &dropped_network));
        assert!(!inspect_exists(&client, "container", &dropped_relay));
        assert!(!inspect_exists(&client, "container", &dropped_loader));
        assert!(!inspect_exists(&client, "container", &dropped_worker));
        assert!(!inspect_exists(&client, "volume", &dropped_volume));
        assert!(!dropped_dir.exists());

        // A kill-9 cannot run Drop. Seed the exact labeled shape under a
        // definitely-dead owner identity, then prove the next start's
        // recovery removes its relay, internal network, and credential dir.
        let stale_id = uuid::Uuid::new_v4().simple().to_string();
        let stale_network = format!("kranz-egress-{stale_id}");
        let stale_relay = format!("kranz-egress-relay-{stale_id}");
        let stale_loader = format!("kranz-egress-loader-{stale_id}");
        let stale_volume = format!("kranz-egress-secret-{stale_id}");
        let stale_dir = credential_root()
            .unwrap()
            .join(format!("kranz-container-egress-{stale_id}"));
        create_secure_credential_dir(&stale_dir).unwrap();
        write_private(&stale_dir.join("authority"), b"stale").unwrap();
        let stale_labels = [
            (RESOURCE_LABEL, "true".to_string()),
            (OWNER_PID_LABEL, i32::MAX.to_string()),
            (OWNER_TOKEN_LABEL, "dead-owner".to_string()),
            (BOUNDARY_ID_LABEL, stale_id),
            (CREDENTIAL_DIR_LABEL, stale_dir.display().to_string()),
        ];
        let mut create = vec![
            "network".to_string(),
            "create".to_string(),
            "--internal".to_string(),
        ];
        push_labels(&mut create, &stale_labels);
        create.push(stale_network.clone());
        docker_checked(&client, &create, "seed stale internal network").unwrap();
        let mut create_volume = vec!["volume".to_string(), "create".to_string()];
        push_labels(&mut create_volume, &stale_labels);
        create_volume.push(stale_volume.clone());
        docker_checked(&client, &create_volume, "seed stale credential volume").unwrap();
        let mut run = vec![
            "run".to_string(),
            "-d".to_string(),
            "--name".to_string(),
            stale_relay.clone(),
            "--network".to_string(),
            stale_network.clone(),
        ];
        push_labels(&mut run, &stale_labels);
        run.extend([
            crate::sandbox_container::DEFAULT_IMAGE.to_string(),
            "sleep".to_string(),
            "600".to_string(),
        ]);
        docker_checked(&client, &run, "seed stale relay").unwrap();
        let mut create_loader = vec![
            "create".to_string(),
            "--name".to_string(),
            stale_loader.clone(),
            "--network".to_string(),
            "none".to_string(),
            "--mount".to_string(),
            format!("type=volume,src={stale_volume},dst=/opt/kranz"),
        ];
        push_labels(&mut create_loader, &stale_labels);
        create_loader.extend([
            crate::sandbox_container::DEFAULT_IMAGE.to_string(),
            "true".to_string(),
        ]);
        docker_checked(&client, &create_loader, "seed stale credential loader").unwrap();
        recover_stale_boundaries(&client).unwrap();
        assert!(!inspect_exists(&client, "network", &stale_network));
        assert!(!inspect_exists(&client, "container", &stale_relay));
        assert!(!inspect_exists(&client, "container", &stale_loader));
        assert!(!inspect_exists(&client, "volume", &stale_volume));
        assert!(!stale_dir.exists());
    }

    #[test]
    fn relay_script_binds_only_to_internal_worker_network_alias() {
        assert!(RELAY_SCRIPT.contains("BIND_HOST = socket.gethostbyname(\"kranz-egress\")"));
        assert!(RELAY_SCRIPT.contains("asyncio.start_server(relay, BIND_HOST, 3128)"));
        assert!(!RELAY_SCRIPT.contains("0.0.0.0"));
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn container_egress_v2_refuses_pre_admission_before_spawning_docker() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        let marker = bin.path().join("docker-invoked");
        let fake_docker = bin.path().join("docker");
        std::fs::write(
            &fake_docker,
            format!(
                "#!/bin/sh\ntouch '{}'\nprintf '28.0.0\\n'\n",
                marker.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake_docker, std::fs::Permissions::from_mode(0o700)).unwrap();

        let path_val = format!(
            "{}:{}",
            bin.path().display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let _env = crate::agent_env::EnvTestGuard::engage(&[
            ("PATH", &path_val),
            ("DOCKER_HOST", "tcp://127.0.0.1:2375"),
        ]);

        let mut spec = session_spec(root.path(), 8443);
        spec.sandbox
            .as_mut()
            .unwrap()
            .container
            .as_mut()
            .unwrap()
            .image = crate::acp_worker::RESOURCE_IMAGE.to_string();
        let paths = MissionPaths::new(root.path(), "m-egress-v2-preadmission");
        let err = ContainerEgressBoundary::start(&mut spec, &paths)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("ACP worker profile refused") && err.contains("DOCKER_HOST"),
            "expected ACP v2 host admission refusal before docker spawn, got: {err}"
        );
        assert!(
            !marker.exists(),
            "docker must never be spawned before ACP v2 host admission succeeds"
        );
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn container_egress_clears_ambient_env_and_refuses_worker_writable_docker() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        let env_dump = bin.path().join("docker-env.txt");
        let fake_docker = bin.path().join("docker");
        std::fs::write(
            &fake_docker,
            format!(
                "#!/bin/sh\nenv > '{}'\nprintf '24.0.0\\n'\n",
                env_dump.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake_docker, std::fs::Permissions::from_mode(0o700)).unwrap();

        let orig_path = std::env::var("PATH").unwrap_or_default();
        let path_val = format!("{}:{orig_path}", bin.path().display());
        let _env = crate::agent_env::EnvTestGuard::engage(&[
            ("PATH", &path_val),
            ("DOCKER_CONTEXT", ""),
            ("DOCKER_HOST", "unix:///fixture.sock"),
            ("ANTHROPIC_API_KEY", "sk-ambient-secret-must-not-leak"),
            ("AWS_SECRET_ACCESS_KEY", "aws-ambient-secret-must-not-leak"),
        ]);

        let mut spec = session_spec(root.path(), 8443);
        let paths = MissionPaths::new(root.path(), "m-egress-env-clear");
        // Give the sandbox the fixture's own mission directory. The control
        // executable check treats the checkout above the nearest `.kranz`
        // ancestor of `mission_dir` as worker-writable. With the helper's
        // default (the tempdir itself) a TMPDIR inside a real mission
        // directory, as the contract gate's is, makes that the operator's
        // checkout, and `bin` falls inside it.
        spec.sandbox.as_mut().unwrap().inputs.mission_dir = paths.mission_dir();
        // Fails at version floor (24.0.0 < 25.0.5) right after invoking fake_docker once.
        let err = ContainerEgressBoundary::start(&mut spec, &paths)
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains(">= 25.0.5"), "{err}");
        let recorded_env = std::fs::read_to_string(&env_dump).unwrap();
        assert!(!recorded_env.contains("sk-ambient-secret-must-not-leak"));
        assert!(!recorded_env.contains("aws-ambient-secret-must-not-leak"));

        // Putting `docker` inside worker-writable `session_cwd` on PATH must fail closed.
        let writable_bin = root.path().join("bin");
        std::fs::create_dir_all(&writable_bin).unwrap();
        let writable_docker = writable_bin.join("docker");
        std::fs::write(&writable_docker, "#!/bin/sh\nprintf '28.0.0\\n'\n").unwrap();
        std::fs::set_permissions(&writable_docker, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::env::set_var("PATH", format!("{}:{orig_path}", writable_bin.display()));
        let refused = ContainerEgressBoundary::start(&mut spec, &paths)
            .await
            .unwrap_err()
            .to_string();
        assert!(refused.contains("worker-writable"), "{refused}");
    }
}
