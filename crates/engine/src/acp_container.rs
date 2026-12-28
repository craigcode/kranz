//! Docker-backed ACP lifetime proof. Configuration admission remains separate:
//! a transport fixture does not certify a vendor runtime or authentication.
//! The private, read-only host lease is checked by a non-dumpable guest PID 1.
//! Engine death therefore stops the namespace without relying on a Drop handler,
//! stdin EOF, a cooperative adapter, or a host process-group kill.

use crate::backend::SessionSpec;
use crate::error::{EngineError, Result};
use crate::gate_evaluation::subprocess::DockerEvaluator;
use crate::sandbox::{SandboxBackend, SandboxInputs};
use crate::sandbox_container::{ContainerRuntime, MountProof};
use std::collections::HashMap;
use std::io::{Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::task::JoinHandle;

const SUPERVISOR: &str = include_str!("acp_container/supervisor.py");
const RESOURCE_SUPERVISOR: &str = include_str!("acp_container/supervisor_resources.py");
const GUEST_CONTROL: &str = "/kranz-owned-session";
const CREATE_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_LAUNCH_BYTES: usize = 1024 * 1024;

fn error(message: impl std::fmt::Display) -> EngineError {
    EngineError::Backend(format!("ACP container: {message}"))
}

pub(crate) struct OwnedContainer {
    id: Option<String>,
    alive: std::sync::Arc<AtomicBool>,
    client: DockerEvaluator,
    name: String,
    owner: String,
    image: String,
    root: Option<tempfile::TempDir>,
    launch: Option<Vec<u8>>,
    heartbeat: Option<JoinHandle<()>>,
    creation_started: bool,
    creation_finished: bool,
    removed: bool,
    resources: Option<crate::acp_worker::Resources>,
    observation_file: Option<std::fs::File>,
    observation_started_at: crate::timestamp::Timestamp,
    resource_evidence: Option<crate::acp_resources::ResourceEvidence>,
}

/// Apply a profile revision's ceilings to the create argv. The shared
/// prologue's `--pids-limit` is replaced in place so it appears once (or
/// added if a future prologue drops it); `None` leaves the reviewed argv
/// byte-identical.
pub(crate) fn apply_resources(
    create: &mut Vec<String>,
    image_index: usize,
    resources: Option<crate::acp_worker::Resources>,
) {
    let Some(r) = resources else { return };
    let mut flags = Vec::new();
    match create.iter().position(|arg| arg == "--pids-limit") {
        Some(at) if at + 1 < image_index => create[at + 1] = r.pids.to_string(),
        _ => flags.extend(["--pids-limit".into(), r.pids.to_string()]),
    }
    let fsize = u64::from(r.fsize_mib) * 1024 * 1024;
    flags.extend([
        format!("--memory={}m", r.memory_mib),
        format!("--memory-swap={}m", r.memory_mib),
        format!("--cpus={}.{:03}", r.cpu_millis / 1000, r.cpu_millis % 1000),
        format!("--shm-size={}m", r.tmpfs_mib),
        "--cgroupns=private".into(),
        "--ulimit".into(),
        format!("nofile={0}:{0}", r.nofile),
        "--ulimit".into(),
        format!("fsize={fsize}:{fsize}"),
    ]);
    let guest_argv = create.split_off(image_index);
    create.extend(flags);
    // Keep the stopped namespace until its host-observed state is captured.
    // Drop/explicit cleanup still remove it; owner death retains an exited
    // namespace and the private recovery ledger, never a live unleased worker.
    create.retain(|arg| arg != "--rm");
    for i in 1..create.len() {
        if create[i - 1] == "--tmpfs" {
            create[i].push_str(&format!(",size={}m", r.tmpfs_mib));
        }
    }
    create.extend(guest_argv);
}

impl OwnedContainer {
    #[cfg(test)]
    pub(crate) async fn prepare(
        spec: &SessionSpec,
        program: &Path,
        args: &[String],
        resources: Option<crate::acp_worker::Resources>,
    ) -> Result<(Self, tokio::process::Command)> {
        Self::prepare_with_host(spec, program, args, resources, None).await
    }

    pub(crate) async fn prepare_with_host(
        spec: &SessionSpec,
        program: &Path,
        args: &[String],
        resources: Option<crate::acp_worker::Resources>,
        admitted_host: Option<&crate::acp_worker::admission::AdmittedHost>,
    ) -> Result<(Self, tokio::process::Command)> {
        let resolved = spec
            .sandbox
            .as_ref()
            .ok_or_else(|| error("missing sandbox"))?;
        let container = resolved
            .container
            .as_ref()
            .ok_or_else(|| error("missing runtime/image"))?;
        if resolved.backend != SandboxBackend::Container
            || container.runtime != ContainerRuntime::Docker
            || resolved.inputs.enforce == crate::types::SandboxEnforce::Off
        {
            return Err(error(
                "only an enforced private Linux Docker namespace is supported",
            ));
        }
        if !program.is_absolute() || !pinned_image(&container.image) {
            return Err(error(
                "requires an absolute guest executable and immutable image digest",
            ));
        }
        if crate::sandbox::absolutize(&spec.cwd)
            != crate::sandbox::absolutize(&resolved.inputs.session_cwd)
        {
            return Err(error("session working directory differs from sandbox"));
        }
        crate::sandbox_container::validate_sandbox_container_inputs(&resolved.inputs)
            .map_err(error)?;
        let filtered_network = resolved.inputs.enforce == crate::types::SandboxEnforce::FsNet
            && !resolved.inputs.egress.is_empty();
        if filtered_network
            && (!container
                .network
                .as_deref()
                .is_some_and(|n| n.starts_with("kranz-egress-"))
                || spec
                    .env
                    .get(crate::egress_proxy::HTTPS_PROXY_ENV)
                    .map(String::as_str)
                    != Some("http://kranz-egress:3128"))
        {
            return Err(error(
                "filtered egress requires the engine-owned internal relay network",
            ));
        }
        crate::sandbox::validate_git_config_protection(&resolved.inputs, true)?;
        let (docker, client) = match admitted_host {
            Some(host) => (host.docker.clone(), host.client.clone()),
            None => {
                let docker = trusted_docker(&resolved.inputs)?;
                let client = DockerEvaluator::new(&docker).map_err(error)?;
                (docker, client)
            }
        };
        if filtered_network {
            let network = client
                .control(&[
                    "network".into(),
                    "inspect".into(),
                    container.network.clone().expect("checked filtered network"),
                ])
                .await
                .map_err(error)?;
            let metadata: serde_json::Value =
                crate::strict_json::parse(&network.stdout).map_err(error)?;
            let network = metadata
                .get(0)
                .filter(|_| network.code == Some(0))
                .ok_or_else(|| error("cannot inspect filtered network"))?;
            let owner = crate::container_egress::owner_identity_hash(std::process::id() as i32)
                .ok_or_else(|| error("cannot verify network owner identity"))?;
            if network["Internal"] != true
                || network["Labels"]["com.kranz.egress-boundary"] != "true"
                || network["Labels"]["com.kranz.owner-pid"]
                    .as_str()
                    .and_then(|pid| pid.parse::<u32>().ok())
                    != Some(std::process::id())
                || network["Labels"]["com.kranz.owner-token"] != owner
            {
                return Err(error(
                    "filtered network is not internal and owned by this engine",
                ));
            }
        }
        let image = client
            .control(&["image".into(), "inspect".into(), container.image.clone()])
            .await
            .map_err(error)?;
        if image.code != Some(0) {
            return Err(error(
                "pinned image must already be installed; no implicit pull",
            ));
        }
        let image: serde_json::Value = crate::strict_json::parse(&image.stdout).map_err(error)?;
        let image = image
            .get(0)
            .ok_or_else(|| error("missing image inspection"))?;
        if (image["Id"].as_str() != Some(&container.image)
            && !image["RepoDigests"]
                .as_array()
                .is_some_and(|list| list.iter().any(|v| v.as_str() == Some(&container.image))))
            || image["Os"] != "linux"
            || image["Config"]["Volumes"]
                .as_object()
                .is_some_and(|v| !v.is_empty())
        {
            return Err(error(
                "image digest/platform/anonymous-volume policy is not satisfied",
            ));
        }
        let root = tempfile::Builder::new()
            .prefix("kranz-acp-owned-")
            .tempdir_in(crate::backend_claude::scratch_root_base())
            .map_err(error)?;
        let canonical = root.path().canonicalize().map_err(error)?;
        #[cfg(test)]
        if resources.is_some() {
            std::fs::write(
                canonical.join("qualification.py"),
                include_str!("acp_container/qualification_workload.py"),
            )
            .map_err(error)?;
        }
        for writable in std::iter::once(&resolved.inputs.session_cwd)
            .chain(std::iter::once(&resolved.inputs.tmpdir))
            .chain(&resolved.inputs.extra_write)
        {
            if canonical.starts_with(crate::sandbox::absolutize(writable)) {
                return Err(error(
                    "host lease must be outside every worker-writable root",
                ));
            }
        }
        std::fs::create_dir_all(&resolved.inputs.tmpdir).map_err(error)?;
        let declared_roots = crate::sandbox_container::declared_mount_roots(
            &resolved.inputs.session_cwd,
            &resolved.inputs.mission_dir,
            &resolved.inputs.extra_write,
        );
        let already_proven = crate::acp_worker::take_session_proven_roots(
            &spec.session_id,
            &container.image,
            admitted_host.is_some(),
        );
        let roots: Vec<PathBuf> = declared_roots
            .into_iter()
            .filter(|r| {
                let key = crate::sandbox_container::canonical_mount_root_key(r);
                !already_proven.contains(&key)
            })
            .collect();
        let runtime = container.runtime;
        let pin = container.image.clone();
        let proof_root = canonical.clone();
        let admitted_client = admitted_host.map(|_| client.clone());
        let proof = tokio::task::spawn_blocking(move || {
            let mut roots = roots;
            roots.push(proof_root);
            match admitted_client {
                Some(client) => {
                    crate::sandbox_container::prove_mount_roots_with_client(&client, &roots, &pin)
                }
                None => crate::sandbox_container::prove_mount_roots(runtime, &roots, &pin),
            }
        })
        .await
        .map_err(error)?;
        if let MountProof::Failed(why) = proof {
            return Err(error(format!("host mount proof failed: {why}")));
        }
        let name = container
            .name
            .clone()
            .unwrap_or_else(|| format!("kranz-acp-{}", uuid::Uuid::new_v4().simple()));
        if !name.starts_with("kranz-")
            || name.len() > 128
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(error("invalid owned container name"));
        }
        let owner = uuid::Uuid::new_v4().simple().to_string();
        let mut env = HashMap::from([
            (
                "PATH".to_string(),
                "/usr/local/bin:/usr/bin:/bin".to_string(),
            ),
            ("LANG".to_string(), "C.UTF-8".to_string()),
        ]);
        env.extend(spec.env.clone());
        let scratch = crate::sandbox::absolutize(&resolved.inputs.tmpdir)
            .display()
            .to_string();
        env.insert("HOME".into(), scratch.clone());
        env.insert("TMPDIR".into(), scratch);
        let mut argv = vec![program.display().to_string()];
        argv.extend_from_slice(args);
        let supervisor = if resources.is_some() {
            RESOURCE_SUPERVISOR
        } else {
            SUPERVISOR
        };
        private_write(&canonical.join("supervisor.py"), supervisor.as_bytes())?;
        let observation_file = if resources.is_some() {
            std::fs::create_dir(canonical.join("observations")).map_err(error)?;
            Some(
                std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(canonical.join("observations/sample"))
                    .map_err(error)?,
            )
        } else {
            None
        };
        // Credentials cross only the attached stdin, never Docker arguments or
        // the recovery directory, which must survive unconfirmed cleanup.
        let mut launch = serde_json::json!({
            "argv":argv, "cwd":crate::sandbox::absolutize(&spec.cwd), "env":env,
        });
        if let Some(resources) = resources {
            launch["resourceContract"] =
                serde_json::json!({"owner":owner, "sessionSeconds":resources.session_seconds});
        }
        let launch = serde_json::to_vec(&launch)?;
        if launch.len() > MAX_LAUNCH_BYTES {
            return Err(error("launch data exceeds byte limit"));
        }
        private_write(&canonical.join("lease"), &0_u64.to_be_bytes())?;
        private_write(
            &canonical.join("container.json"),
            &serde_json::to_vec(&serde_json::json!({
                "version":1, "name":name, "owner":owner, "image":container.image, "docker":docker,
                "endpoint":client.pinned_endpoint(),
                "ownerPid":std::process::id(), "supervisorSha256":crate::standards_waiver::sha256_hex(supervisor.as_bytes()),
                "ownerIdentity":crate::event_log::process_identity_token(std::process::id() as i32),
                "cleanupConfirmed":false,
                "creationFinished":false,
            }))?,
        )?;
        let mut owned = Self {
            id: None,
            alive: std::sync::Arc::new(AtomicBool::new(true)),
            client,
            name: name.clone(),
            owner: owner.clone(),
            image: container.image.clone(),
            root: Some(root),
            launch: Some(launch),
            heartbeat: None,
            creation_started: false,
            creation_finished: false,
            removed: false,
            resources,
            observation_file,
            observation_started_at: crate::timestamp::Timestamp::now(),
            resource_evidence: None,
        };
        let mut container = container.clone();
        container.name = Some(name.clone());
        let mut create = crate::sandbox_container::try_container_run_args(
            &resolved.inputs,
            &container,
            Path::new("-I"),
            &[
                "-S".into(),
                "-u".into(),
                format!("{GUEST_CONTROL}/supervisor.py"),
                GUEST_CONTROL.into(),
            ],
            spec.env
                .get(crate::egress_proxy::HTTPS_PROXY_ENV)
                .map(String::as_str),
        )
        .map_err(error)?;
        create[0] = "create".into();
        let image_index = create.len() - 6;
        create.splice(
            image_index..image_index,
            [
                "--entrypoint".into(),
                "/usr/local/bin/python3".into(),
                "--init=false".into(),
                "--no-healthcheck".into(),
                "--pull=never".into(),
                "--mount".into(),
                format!(
                    "type=bind,src={},dst={GUEST_CONTROL},readonly",
                    mount_path(&canonical)?
                ),
                "--label".into(),
                format!("com.kranz.acp-owner={owner}"),
            ],
        );
        let image_index = create.len() - 6;
        if resources.is_some() {
            create.splice(
                image_index..image_index,
                [
                    "--mount".into(),
                    format!(
                        "type=bind,src={},dst=/kranz-resource-observation",
                        mount_path(&canonical.join("observations"))?
                    ),
                ],
            );
        }
        let image_index = create.len() - 6;
        apply_resources(&mut create, image_index, resources);
        owned.create(&create, CREATE_TIMEOUT).await?;
        let mut lease = std::fs::OpenOptions::new()
            .write(true)
            .open(canonical.join("lease"))
            .map_err(error)?;
        owned.heartbeat = Some(tokio::spawn(async move {
            let mut sequence = 1_u64;
            loop {
                // Keep one inode: VM shared filesystems need not expose a host
                // rename atomically. A torn counter still proves a recent host
                // write, then expires normally if the owner stops midway.
                if lease.seek(SeekFrom::Start(0)).is_err()
                    || lease.write_all(&sequence.to_be_bytes()).is_err()
                {
                    break; // Failure to renew expires the namespace, never extends it.
                }
                sequence = sequence.wrapping_add(1);
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }));
        let command = owned.client.attached_command(&[
            "start".into(),
            "--attach".into(),
            "--interactive".into(),
            owned
                .id
                .clone()
                .ok_or_else(|| error("created namespace ID missing"))?,
        ]);
        Ok((owned, command))
    }

    async fn create(&mut self, args: &[String], timeout: Duration) -> Result<()> {
        self.creation_started = true;
        let created = self
            .client
            .bounded_control(args, timeout, &AtomicBool::new(false))
            .await
            .map_err(error)?;
        let id = std::str::from_utf8(&created.stdout)
            .unwrap_or_default()
            .trim();
        if created.code != Some(0) || id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(error("could not create owned namespace"));
        }
        self.creation_finished = true;
        self.id = Some(id.to_owned());
        if let Some(root) = &self.root {
            let ledger = root.path().join("container.json");
            if let Ok(bytes) = std::fs::read(&ledger) {
                if let Ok(mut record) = crate::strict_json::parse(&bytes) {
                    if let Some(obj) = record.as_object_mut() {
                        obj.insert("creationFinished".into(), serde_json::json!(true));
                        obj.insert("containerId".into(), serde_json::json!(id));
                        if let Ok(updated) = serde_json::to_vec(&record) {
                            let _ = std::fs::write(&ledger, updated);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Fixture-only admission for the terminal contract. No released adapter
    /// profile may silently acquire this new execution path.
    pub(crate) fn terminal_context(
        &self,
        spec: &SessionSpec,
    ) -> Result<crate::acp_terminal::Context> {
        let sandbox = spec
            .sandbox
            .as_ref()
            .ok_or_else(|| error("terminal boundary missing"))?;
        if self.removed
            || !self.alive.load(std::sync::atomic::Ordering::Acquire)
            || self.image != crate::acp_terminal::FIXTURE_IMAGE
            || sandbox.inputs.enforce != crate::types::SandboxEnforce::FsNet
            || !sandbox.inputs.egress.is_empty()
            || !sandbox.inputs.extra_write.is_empty()
            || !spec.writable
        {
            return Err(error("terminal provider profile is not qualified"));
        }
        let root = self
            .root
            .as_ref()
            .ok_or_else(|| error("terminal lease missing"))?;
        private_write(
            &root.path().join("terminal.py"),
            include_bytes!("acp_container/terminal.py"),
        )?;
        let scratch = crate::sandbox::absolutize(&sandbox.inputs.tmpdir)
            .join(format!("terminal-home-{}", uuid::Uuid::new_v4().simple()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&scratch)
            .map_err(error)?;
        Ok(crate::acp_terminal::Context {
            client: self.client.clone(),
            container_id: self
                .id
                .clone()
                .ok_or_else(|| error("terminal namespace unconfirmed"))?,
            image: self.image.clone(),
            workspace: crate::sandbox::absolutize(&spec.cwd),
            scratch,
            alive: self.alive.clone(),
        })
    }

    pub(crate) async fn write_launch(
        &mut self,
        stdin: &mut tokio::process::ChildStdin,
    ) -> Result<()> {
        let launch = self
            .launch
            .take()
            .ok_or_else(|| error("launch already sent"))?;
        tokio::time::timeout(Duration::from_secs(5), async {
            stdin
                .write_all(&(launch.len() as u32).to_be_bytes())
                .await?;
            stdin.write_all(&launch).await?;
            stdin.flush().await
        })
        .await
        .map_err(|_| error("launch input timed out"))?
        .map_err(error)
    }

    pub(crate) fn receipt(&self) -> serde_json::Value {
        serde_json::json!({
            "backend":"docker", "image":self.image, "owner":self.owner,
            "supervisorSha256":crate::standards_waiver::sha256_hex(if self.resources.is_some() { RESOURCE_SUPERVISOR } else { SUPERVISOR }.as_bytes()),
            "leaseSeconds":5, "resources":self.resources,
            "credentialSource":"caller-supplied-session-environment-and-scratch",
            "providerCompatibilityCertified":false,
        })
    }

    fn stop_lease(&mut self) {
        self.alive
            .store(false, std::sync::atomic::Ordering::Release);
        if let Some(task) = self.heartbeat.take() {
            task.abort();
        }
        if let Some(root) = &self.root {
            let _ = std::fs::remove_file(root.path().join("lease"));
        }
    }

    pub(crate) async fn remove(&mut self) -> Result<()> {
        self.stop_lease();
        if self.removed {
            return Ok(());
        }
        self.observe_resources().await;
        let result = remove(
            &self.client,
            &self.owner,
            self.creation_started,
            self.creation_finished,
        )
        .await;
        if result.is_ok() {
            self.removed = true;
            if let Some(evidence) = &mut self.resource_evidence {
                evidence.namespace_cleanup_confirmed = true;
            }
            if let Some(root) = self.root.take() {
                let path = root.keep();
                crate::sandbox_container::remove_owned_tree_nofollow(&path).map_err(error)?;
            }
        }
        result.map_err(|why| {
            error(format!(
                "{why}; retained recovery ledger: {}",
                self.root
                    .as_ref()
                    .map(|r| r.path().display().to_string())
                    .unwrap_or_default()
            ))
        })
    }

    pub(crate) fn resource_evidence(&self) -> Option<crate::acp_resources::ResourceEvidence> {
        self.resource_evidence.clone()
    }

    async fn observe_resources(&mut self) {
        let (Some(limits), Some(id)) = (self.resources, self.id.as_ref()) else {
            return;
        };
        if self.resource_evidence.is_some() {
            return;
        }
        // Stop an unfinished namespace before sampling its final Docker state.
        // The id came from our create response, never from the peer.
        let _ = self.client.control(&["kill".into(), id.clone()]).await;
        let inspected = self.client.control(&["inspect".into(), id.clone()]).await;
        let mut unavailable = Vec::new();
        let state = match inspected {
            Ok(output) if output.code == Some(0) => {
                let parsed = crate::strict_json::parse(&output.stdout).ok();
                parsed
                    .as_ref()
                    .and_then(|v| inspected_state(v, id, &self.owner))
            }
            _ => None,
        };
        if state.is_none() {
            unavailable.push("owned-container inspection unavailable or invalid".into());
        }
        let sample = self
            .observation_file
            .as_ref()
            .and_then(|file| read_resource_sample(file, &self.owner));
        if sample.is_none() {
            unavailable.push("protected supervisor observation unavailable or invalid".into());
        }
        self.resource_evidence = Some(crate::acp_resources::ResourceEvidence {
            container_id: id.clone(),
            image: self.image.clone(),
            supervisor_sha256: crate::standards_waiver::sha256_hex(RESOURCE_SUPERVISOR.as_bytes()),
            owner: self.owner.clone(),
            limits,
            observation_started_at: self.observation_started_at,
            observation_finished_at: crate::timestamp::Timestamp::now(),
            state,
            sample,
            unavailable,
            namespace_cleanup_confirmed: false,
            failure: None,
            terminal_budget_hit: Default::default(),
        });
    }
}

fn inspected_state(
    value: &serde_json::Value,
    id: &str,
    owner: &str,
) -> Option<crate::acp_resources::ContainerState> {
    let entries = value.as_array()?;
    if entries.len() != 1 {
        return None;
    }
    let v = &entries[0];
    if v["Id"].as_str()? != id || v["Config"]["Labels"]["com.kranz.acp-owner"].as_str()? != owner {
        return None;
    }
    Some(crate::acp_resources::ContainerState {
        running: v["State"]["Running"].as_bool()?,
        oom_killed: v["State"]["OOMKilled"].as_bool()?,
        exit_code: v["State"]["ExitCode"].as_i64()?,
    })
}

fn read_resource_sample(file: &std::fs::File, owner: &str) -> Option<crate::acp_resources::Sample> {
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::FileExt;
    let mut bytes = [0_u8; 4129];
    let count = file.read_at(&mut bytes, 0).ok()?;
    if !(33..=4128).contains(&count) || Sha256::digest(&bytes[32..count])[..] != bytes[..32] {
        return None;
    }
    let sample: crate::acp_resources::Sample =
        serde_json::from_value(crate::strict_json::parse(&bytes[32..count]).ok()?).ok()?;
    (sample.owner == owner).then_some(sample)
}

impl Drop for OwnedContainer {
    fn drop(&mut self) {
        self.stop_lease();
        let Some(root) = self.root.take() else {
            return;
        };
        if self.removed || !self.creation_started {
            let path = root.keep();
            let _ = crate::sandbox_container::remove_owned_tree_nofollow(&path);
            return;
        }
        let client = self.client.clone();
        let name = self.name.clone();
        let owner = self.owner.clone();
        let path = root.keep();
        let recovery_path = path.clone();
        let finished = self.creation_finished;
        // The lease already stopped. This bounded cleanup is a second line;
        // engine SIGKILL skips Drop but still cannot renew the guest lease.
        if let Err(error) = std::thread::Builder::new().name("acp-container-cleanup".into()).spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
            if matches!(runtime, Ok(runtime) if runtime.block_on(remove(&client, &owner, true, finished)).is_ok()) {
                let _ = crate::sandbox_container::remove_owned_tree_nofollow(&path);
            } else {
                tracing::error!(container = %name, ledger = %path.display(), "ACP namespace cleanup is unconfirmed");
            }
        }) {
            tracing::error!(%error, ledger = %recovery_path.display(), "ACP cleanup thread unavailable; lease has expired");
        }
    }
}

async fn owned_ids(client: &DockerEvaluator, owner: &str) -> Result<Vec<String>> {
    let listing = client
        .control(&[
            "container".into(),
            "ls".into(),
            "--all".into(),
            "--no-trunc".into(),
            "--filter".into(),
            format!("label=com.kranz.acp-owner={owner}"),
            "--format".into(),
            "{{.ID}}".into(),
        ])
        .await
        .map_err(error)?;
    if listing.code != Some(0) {
        return Err(error("cannot inspect owned namespaces"));
    }
    let text = std::str::from_utf8(&listing.stdout).map_err(error)?;
    let ids: Vec<String> = text.split_whitespace().map(str::to_string).collect();
    if ids.len() > 1
        || ids
            .iter()
            .any(|id| id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(error("ambiguous owned namespace inventory"));
    }
    Ok(ids)
}

async fn remove(
    client: &DockerEvaluator,
    owner: &str,
    started: bool,
    finished: bool,
) -> Result<()> {
    if !started {
        return Ok(());
    }
    // An immutable random owner label prevents create/name collisions from
    // deleting someone else's container. Delete the inspected ID, never a name
    // that could be rebound between inspection and removal.
    let ids = owned_ids(client, owner).await?;
    if ids.is_empty() && !finished {
        return Err(error(
            "container creation was interrupted; daemon outcome remains uncertain",
        ));
    }
    for id in ids {
        let _ = client
            .control(&["rm".into(), "--force".into(), id])
            .await
            .map_err(error)?;
    }
    // `--rm` can start asynchronous deletion before our explicit rm arrives.
    // A successful rm request or an "already in progress" response is not an
    // absence receipt. Poll within the existing five-second control budget.
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if owned_ids(client, owner).await?.is_empty() {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .map_err(|_| error("daemon removal could not be confirmed within deadline"))?
}

fn pinned_image(image: &str) -> bool {
    let digest = image
        .strip_prefix("sha256:")
        .or_else(|| image.rsplit_once("@sha256:").map(|(_, d)| d));
    digest.is_some_and(|d| {
        d.len() == 64
            && d.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn mount_path(path: &Path) -> Result<&str> {
    path.to_str()
        .filter(|s| !s.is_empty() && !s.contains([':', ',', '\n', '\r']))
        .ok_or_else(|| error("invalid host mount path"))
}

fn private_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(error)?;
    file.write_all(bytes).map_err(error)
}

fn trusted_docker(inputs: &SandboxInputs) -> Result<PathBuf> {
    trusted_control_program(inputs, "docker")
}

pub(crate) fn trusted_control_program(inputs: &SandboxInputs, program: &str) -> Result<PathBuf> {
    trusted_control_program_from_env(inputs, program, std::env::var_os("PATH").as_deref())
}

pub(crate) fn trusted_control_program_from_env(
    inputs: &SandboxInputs,
    program: &str,
    path_env: Option<&std::ffi::OsStr>,
) -> Result<PathBuf> {
    let label = match program {
        "docker" => "Docker",
        "colima" => "Colima",
        other => other,
    };
    if program.is_empty()
        || Path::new(program)
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(error(format!("trusted {label} executable unavailable")));
    }
    let primary = inputs
        .mission_dir
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == ".kranz"))
        .and_then(Path::parent)
        .filter(|p| !p.as_os_str().is_empty());
    let in_forbidden = |target: &Path| -> bool {
        let abs_target = crate::sandbox::absolutize(target);
        std::iter::once(inputs.session_cwd.as_path())
            .chain(std::iter::once(inputs.tmpdir.as_path()))
            .chain(inputs.extra_write.iter().map(PathBuf::as_path))
            .chain(primary)
            .any(|forbidden| {
                let abs_forbidden = crate::sandbox::absolutize(forbidden);
                abs_target.starts_with(&abs_forbidden)
                    || target.starts_with(&abs_forbidden)
                    || forbidden.canonicalize().ok().is_some_and(|canon| {
                        abs_target.starts_with(&canon) || target.starts_with(&canon)
                    })
            })
    };
    for root in std::env::split_paths(&path_env.unwrap_or_default()).filter(|p| p.is_absolute()) {
        if in_forbidden(&root) {
            return Err(error(format!(
                "{label} control executable is worker-writable"
            )));
        }
        if let Ok(candidate) = root.join(program).canonicalize() {
            let Ok(meta) = std::fs::metadata(&candidate) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if meta.permissions().mode() & 0o111 == 0 {
                    continue;
                }
            }
            if in_forbidden(&candidate) {
                return Err(error(format!(
                    "{label} control executable is worker-writable"
                )));
            }
            return Ok(candidate);
        }
    }
    Err(error(format!("trusted {label} executable unavailable")))
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LedgerRecoveryReport {
    pub inspected: usize,
    pub removed: Vec<String>,
    pub skipped_live: usize,
    pub unconfirmed: Vec<String>,
}

/// Reap dead-owner `kranz-acp-owned-*` recovery ledgers under `scratch_root`.
///
/// Only ledgers whose recorded `ownerPid` + `ownerIdentity` is provably no
/// longer running and whose recorded `docker` binary matches `expected_docker`
/// are eligible. A ledger directory is deleted only after `remove` confirms the
/// `com.kranz.acp-owner=<owner>` container is absent from the daemon inventory.
pub async fn recover_dead_owner_ledgers(
    scratch_root: &Path,
    expected_docker: &Path,
) -> Result<LedgerRecoveryReport> {
    use std::io::Read;
    let expected_canonical = expected_docker
        .canonicalize()
        .unwrap_or_else(|_| expected_docker.to_path_buf());
    let client = DockerEvaluator::new(&expected_canonical).map_err(error)?;
    let mut report = LedgerRecoveryReport::default();
    let entries = std::fs::read_dir(scratch_root).map_err(error)?;
    for entry in entries {
        let entry = entry.map_err(error)?;
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.starts_with("kranz-acp-owned-") {
            continue;
        }
        report.inspected += 1;
        let ledger_dir = entry.path();
        let Ok(dir_meta) = std::fs::symlink_metadata(&ledger_dir) else {
            report.unconfirmed.push(name_str.to_owned());
            continue;
        };
        if !dir_meta.file_type().is_dir()
            || !crate::sandbox_container::mount_proof::owned_private(&dir_meta)
        {
            report.unconfirmed.push(name_str.to_owned());
            continue;
        }
        let record_path = ledger_dir.join("container.json");
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&record_path);
        let Ok(file) = file else {
            report.unconfirmed.push(name_str.to_owned());
            continue;
        };
        let Ok(file_meta) = file.metadata() else {
            report.unconfirmed.push(name_str.to_owned());
            continue;
        };
        if !file_meta.is_file()
            || file_meta.len() > 64 * 1024
            || !crate::sandbox_container::mount_proof::owned_private(&file_meta)
        {
            report.unconfirmed.push(name_str.to_owned());
            continue;
        }
        let mut bytes = Vec::new();
        if file.take(64 * 1024 + 1).read_to_end(&mut bytes).is_err() || bytes.len() > 64 * 1024 {
            report.unconfirmed.push(name_str.to_owned());
            continue;
        }
        let Ok(record) = crate::strict_json::parse(&bytes) else {
            report.unconfirmed.push(name_str.to_owned());
            continue;
        };
        let valid_version = record.get("version").and_then(|v| v.as_u64()) == Some(1);
        let owner = record.get("owner").and_then(|v| v.as_str()).filter(|s| {
            s.len() == 32
                && s.bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        });
        let recorded_docker = record
            .get("docker")
            .and_then(|v| v.as_str())
            .map(PathBuf::from);
        let owner_pid = record
            .get("ownerPid")
            .and_then(|v| v.as_u64())
            .and_then(|v| u32::try_from(v).ok())
            .filter(|pid| *pid > 0);
        let owner_identity = record
            .get("ownerIdentity")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty());
        let (true, Some(owner), Some(recorded_docker), Some(owner_pid), Some(owner_identity)) = (
            valid_version,
            owner,
            recorded_docker,
            owner_pid,
            owner_identity,
        ) else {
            report.unconfirmed.push(name_str.to_owned());
            continue;
        };
        // Match mount_proof's CTR-3 discipline: fail closed when identity
        // lookup cannot prove the owner is gone (an uncertain probe never
        // reports Dead).
        if !crate::sandbox_container::mount_proof::owner_pid_is_provably_dead(
            owner_pid,
            Some(owner_identity),
        ) {
            report.skipped_live += 1;
            continue;
        }
        let recorded_canonical = recorded_docker
            .canonicalize()
            .unwrap_or_else(|_| recorded_docker.clone());
        if recorded_canonical != expected_canonical && recorded_docker != expected_docker {
            report.unconfirmed.push(owner.to_owned());
            continue;
        }
        let ledger_client = match record.get("endpoint") {
            None | Some(serde_json::Value::Null) => client.clone(),
            Some(serde_json::Value::String(ep))
                if !ep.trim().is_empty()
                    && crate::sandbox_container::mount_proof::owned_local_socket(ep) =>
            {
                let mut pinned = client.clone();
                if pinned.pin_local_endpoint(ep).is_err() {
                    report.unconfirmed.push(owner.to_owned());
                    continue;
                }
                pinned
            }
            Some(_) => {
                report.unconfirmed.push(owner.to_owned());
                continue;
            }
        };
        let creation_finished = match record.get("creationFinished").and_then(|v| v.as_bool()) {
            Some(true) => true,
            Some(false) => file_meta
                .modified()
                .ok()
                .and_then(|m| m.elapsed().ok())
                .is_some_and(|age| age > CREATE_TIMEOUT),
            None => true,
        };
        if remove(&ledger_client, owner, true, creation_finished)
            .await
            .is_ok()
            && crate::sandbox_container::remove_own_directory_nofollow(&ledger_dir, &[], false)
                .is_ok()
        {
            report.removed.push(owner.to_owned());
        } else {
            report.unconfirmed.push(owner.to_owned());
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests;
