//! Kill a child's whole descendant tree, not only its process group.
//!
//! Every child spawns as the leader of its own process group and cleanup
//! signals that group. A descendant that calls `setsid` (or `setpgid`) leaves
//! the group and used to outlive the mission with whatever access its
//! sandbox gave it (audit M11). Leaving a group does not change who a
//! process's parent is, so this module walks parent links instead.
//!
//! The walk starts from the leader's pid, which is only safe while the leader
//! is UNREAPED: a reaped pid can be reused by an unrelated process. Callers
//! hold the `Child` and call this before `wait`.
//!
//! Known limit: a descendant whose parent has already exited is reparented to
//! the init process and no longer has a parent link to follow. A process that
//! double-forks and lets the middle process exit before cleanup runs is not
//! found here. An OS-level boundary (a pid namespace, a job object) is what
//! closes that; on macOS there is none to use.

use tokio::process::Child;

/// Observe the leader without releasing its PID. A process group can
/// outlive the CLI, and its numeric ID can be reused after we reap it.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) fn leader_has_exited(pid: u32) -> std::io::Result<bool> {
    // SAFETY: zeroed siginfo_t is a valid output buffer. WNOWAIT leaves
    // our owned child unreaped even if its exit status is available.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let result = unsafe {
        libc::waitid(
            libc::P_PID,
            pid as libc::id_t,
            &mut info,
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        )
    };
    if result != 0 {
        let error = std::io::Error::last_os_error();
        if error.kind() == std::io::ErrorKind::Interrupted {
            return Ok(false);
        }
        return Err(error);
    }
    Ok(unsafe { info.si_pid() != 0 })
}

/// Used only to classify an abort racing a successful result. On the
/// native sandbox hosts, cleanup still needs the unreaped leader.
pub(crate) fn session_already_exited(child: &mut Child) -> bool {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if let Some(pid) = child.id() {
        return leader_has_exited(pid).unwrap_or(false);
    }
    matches!(child.try_wait(), Ok(Some(_)))
}

/// A tool can inherit stdout and hold it open after the CLI exits.
/// Observe the leader alongside the read, preserving buffered events.
pub(crate) async fn next_session_line(
    child: &mut Child,
    lines: &mut crate::stream_bounds::BoundedLines<tokio::process::ChildStdout>,
) -> std::io::Result<Option<String>> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if let Some(pid) = child.id() {
        let line = lines.next_line();
        tokio::pin!(line);
        tokio::select! {
            biased;
            exited = crate::command_exec::control_leader_exited(pid) => {
                exited?;
                crate::backend_claude::kill_group(pid as i32);
                return tokio::time::timeout(std::time::Duration::from_secs(5), line)
                    .await
                    .map_err(|_| std::io::Error::other("session stdout remained open after group cleanup"))?;
            }
            result = &mut line => return result,
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let _ = child;
    lines.next_line().await
}

/// Sweep same-group tools even if they closed their pipes before exit.
/// An abort also walks still-linked descendants while the leader is live.
pub(crate) async fn wait_for_session(
    child: &mut Child,
) -> std::io::Result<std::process::ExitStatus> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if let Some(pid) = child.id() {
        crate::command_exec::control_leader_exited(pid).await?;
        crate::backend_claude::kill_group(pid as i32);
    }
    child.wait().await
}

#[cfg(unix)]
pub(crate) async fn abort_session(child: &mut Child) {
    crate::backend_claude::kill_unreaped_group(child);
    let _ = child.start_kill();
    let _ = wait_for_session(child).await;
}

pub(crate) async fn drain_session_stderr(task: Option<tokio::task::JoinHandle<()>>) {
    if let Some(mut task) = task {
        if tokio::time::timeout(std::time::Duration::from_secs(5), &mut task)
            .await
            .is_err()
        {
            task.abort();
            tracing::warn!("session stderr remained open after group cleanup");
        }
    }
}

/// Descendants found per pass are stopped before the next pass, so a tree
/// that keeps forking converges; this bounds the passes regardless.
#[cfg(unix)]
const MAX_PASSES: usize = 8;

/// SIGKILL the process group led by `leader` and every descendant of
/// `leader` found by parent links, whatever group or session it moved to.
/// Returns whether the group signal reached at least one process, matching
/// [`crate::backend_claude::kill_group`].
///
/// `leader` must be a live or zombie child the caller has not reaped.
#[cfg(unix)]
pub(crate) fn kill_tree(leader: i32) -> bool {
    debug_assert!(leader > 0, "kill_tree needs a positive leader pid");
    // Stop the leader first: a leader left running can fork between a
    // discovery pass and the kill, and a child that has already left the
    // group would then be missed by both. Wait briefly for the asynchronous
    // SIGSTOP (or exit) to take effect on the unreaped child before snapshot.
    signal(leader, libc::SIGSTOP);
    wait_briefly_for_stop_or_exit(leader);
    let mut found: Vec<i32> = Vec::new();
    for _ in 0..MAX_PASSES {
        let fresh: Vec<i32> = descendants(leader)
            .into_iter()
            .filter(|pid| !found.contains(pid))
            .collect();
        if fresh.is_empty() {
            break;
        }
        for pid in &fresh {
            // A stopped process cannot fork, so what the next pass finds is
            // only what was created before this signal landed.
            signal(*pid, libc::SIGSTOP);
        }
        found.extend(fresh);
        // Yield briefly so asynchronous SIGSTOP signals reach newly discovered
        // descendants before the confirmation pass runs.
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    // Descendants die before the leader does: the leader's death can
    // orphan a stopped group, which the kernel then continues, and a
    // continued descendant could fork before its own signal arrived.
    for pid in found {
        signal(pid, libc::SIGKILL);
    }
    let delivered = crate::backend_claude::kill_group(leader);
    if !delivered {
        // No group answers to the leader's pid (it moved itself to another
        // group), so the group kill did not end it. Leave it as it was
        // found, running, for the caller's own kill.
        signal(leader, libc::SIGCONT);
    }
    delivered
}

#[cfg(unix)]
fn wait_briefly_for_stop_or_exit(leader: i32) {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(20);
        while std::time::Instant::now() < deadline {
            // SAFETY: zeroed siginfo_t is valid for waitid; WNOWAIT never reaps.
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            let rc = unsafe {
                libc::waitid(
                    libc::P_PID,
                    leader as libc::id_t,
                    &mut info,
                    libc::WSTOPPED | libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                )
            };
            if rc < 0 {
                // ECHILD (not our direct child or already reaped) or EINVAL: stop polling.
                break;
            }
            // SAFETY: si_pid is valid when waitid returns 0 (0 means no state change yet).
            if unsafe { info.si_pid() } != 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let _ = leader;
}

#[cfg(unix)]
fn signal(pid: i32, signal: libc::c_int) {
    if pid > 1 {
        // SAFETY: kill(2) takes a pid and a signal number; no pointers or
        // shared state are involved.
        unsafe {
            libc::kill(pid, signal);
        }
    }
}

/// Every live descendant of `root` (not `root` itself), by parent links.
#[cfg(unix)]
fn descendants(root: i32) -> Vec<i32> {
    let parents = parent_links();
    let mut out: Vec<i32> = Vec::new();
    let mut frontier = vec![root];
    while let Some(parent) = frontier.pop() {
        for (pid, ppid) in &parents {
            if *ppid == parent && *pid != root && !out.contains(pid) {
                out.push(*pid);
                frontier.push(*pid);
            }
        }
    }
    out
}

/// Largest pid buffer the listing grows to; far above any real pid count.
#[cfg(target_os = "macos")]
const MAX_PID_CAPACITY: usize = 1 << 20;

/// Every pid libproc lists, starting from a buffer of `capacity` pids. A
/// count that fills the buffer may have been cut short, so the listing is
/// retried with the buffer doubled until it fits.
#[cfg(target_os = "macos")]
fn list_all_pids(mut capacity: usize) -> Vec<libc::pid_t> {
    loop {
        let mut pids = vec![0 as libc::pid_t; capacity];
        let bytes = (pids.len() * std::mem::size_of::<libc::pid_t>()) as libc::c_int;
        // SAFETY: the buffer is valid for `bytes` bytes of pid_t.
        let filled = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
        if filled <= 0 {
            return Vec::new();
        }
        pids.truncate((filled as usize).min(capacity));
        if pids.len() < capacity || capacity >= MAX_PID_CAPACITY {
            return pids;
        }
        capacity *= 2;
    }
}

/// `(pid, parent pid)` for every process this user can see.
#[cfg(target_os = "macos")]
fn parent_links() -> Vec<(i32, i32)> {
    // SAFETY: a null buffer asks libproc for the number of pids only.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    if count <= 0 {
        return Vec::new();
    }
    // Headroom for processes created between the two calls.
    let pids = list_all_pids(count as usize + 64);
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    pids.into_iter()
        .filter(|pid| *pid > 0)
        .filter_map(|pid| {
            // SAFETY: zeroed is a valid proc_bsdinfo (plain integers and
            // byte arrays); the kernel fills at most `size` bytes of it.
            let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
            let read = unsafe {
                libc::proc_pidinfo(
                    pid,
                    libc::PROC_PIDTBSDINFO,
                    0,
                    (&mut info as *mut libc::proc_bsdinfo).cast(),
                    size,
                )
            };
            (read == size).then_some((pid, info.pbi_ppid as i32))
        })
        .collect()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn parent_links() -> Vec<(i32, i32)> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let pid: i32 = entry.file_name().to_str()?.parse().ok()?;
            let stat = std::fs::read_to_string(entry.path().join("stat")).ok()?;
            // `pid (comm) state ppid ...`; comm may contain spaces and
            // parentheses, so split after the LAST closing one.
            let rest = stat.rsplit_once(')')?.1;
            let ppid: i32 = rest.split_whitespace().nth(1)?.parse().ok()?;
            Some((pid, ppid))
        })
        .collect()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    fn alive(pid: i32) -> bool {
        // SAFETY: signal 0 only checks that the pid can be signalled.
        unsafe { libc::kill(pid, 0) == 0 }
    }

    fn gone_within(pid: i32, limit: std::time::Duration) -> bool {
        let deadline = std::time::Instant::now() + limit;
        while std::time::Instant::now() < deadline {
            if !alive(pid) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[tokio::test]
    async fn session_exit_cleans_background_tools_before_reaping() {
        use crate::stream_bounds::BoundedLines;
        use std::time::Duration;
        // Exercise both EOF orderings, including a tool holding the pipe.
        for redirect in ["", ">/dev/null"] {
            let mut child = tokio::process::Command::new("/bin/sh")
                .env_clear()
                .env("PATH", "/usr/bin:/bin")
                .process_group(0)
                .args(["-c", &format!("sleep 15 {redirect} & echo $!; exit 7")])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .spawn()
                .unwrap();
            let mut lines = BoundedLines::new(child.stdout.take().unwrap());
            let tool = next_session_line(&mut child, &mut lines)
                .await
                .unwrap()
                .unwrap()
                .parse::<i32>()
                .unwrap();
            let eof = tokio::time::timeout(
                Duration::from_secs(3),
                next_session_line(&mut child, &mut lines),
            )
            .await
            .unwrap()
            .unwrap();
            assert!(eof.is_none());
            let pid = child.id().unwrap();
            crate::command_exec::control_leader_exited(pid)
                .await
                .unwrap();
            assert!(session_already_exited(&mut child));
            assert_eq!(child.id(), Some(pid));
            assert_eq!(wait_for_session(&mut child).await.unwrap().code(), Some(7));
            assert!(gone_within(tool, Duration::from_secs(3)));
        }
    }

    /// Audit M11: a descendant that starts its own session leaves the
    /// leader's process group. The group signal alone does not reach it; the
    /// tree kill does.
    #[test]
    fn a_descendant_in_its_own_session_is_killed_with_the_tree() {
        if Command::new("perl").arg("-e").arg("1").status().is_err() {
            eprintln!("SKIP: perl is not available to call setsid");
            return;
        }
        let spawn = || {
            let mut child = Command::new("sh")
                .arg("-c")
                .arg("perl -MPOSIX -e 'POSIX::setsid(); print \"$$\\n\"; $|=1; close(STDOUT); sleep 300' & wait")
                .stdout(Stdio::piped())
                .process_group(0)
                .spawn()
                .expect("spawn leader");
            let mut line = String::new();
            BufReader::new(child.stdout.take().expect("stdout"))
                .read_line(&mut line)
                .expect("read escapee pid");
            let escapee: i32 = line.trim().parse().expect("escapee pid");
            (child, escapee)
        };

        // The gap being closed: the group signal leaves the escapee running.
        let (mut child, escapee) = spawn();
        let leader = child.id() as i32;
        assert!(crate::backend_claude::kill_group(leader));
        let _ = child.wait();
        assert!(
            !gone_within(escapee, std::time::Duration::from_millis(300)),
            "a setsid descendant should survive a group-only kill"
        );
        signal(escapee, libc::SIGKILL);

        let (mut child, escapee) = spawn();
        let leader = child.id() as i32;
        assert!(alive(escapee));
        assert!(kill_tree(leader));
        let _ = child.wait();
        assert!(
            gone_within(escapee, std::time::Duration::from_secs(5)),
            "the tree kill must reach a descendant outside the group"
        );
    }

    /// A leader that answers a child's stop or death by reporting it and
    /// forking another child, in its own session, gets no chance to: the
    /// leader is stopped before discovery, so it never runs again, nothing
    /// is born between the last pass and the kill, and it reports nothing.
    /// Every descendant holds the leader's stdout, so end of file on it
    /// means all of them are gone.
    #[test]
    fn a_leader_that_forks_when_a_child_stops_gets_no_chance_to() {
        use std::io::Read as _;
        if Command::new("perl").arg("-e").arg("1").status().is_err() {
            eprintln!("SKIP: perl is not available to call setsid");
            return;
        }
        const LEADER: &str = "use POSIX; \
             sub escapee { if (fork() == 0) { POSIX::setsid(); sleep 20; exit 0 } } \
             escapee(); syswrite(STDOUT, \"ready\\n\"); \
             while (1) { if (waitpid(-1, WUNTRACED) > 0) { syswrite(STDOUT, \"ran\\n\"); escapee() } }";
        for _ in 0..5 {
            let mut child = Command::new("perl")
                .arg("-e")
                .arg(LEADER)
                .stdout(Stdio::piped())
                .process_group(0)
                .spawn()
                .expect("spawn leader");
            let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));
            let mut line = String::new();
            stdout.read_line(&mut line).expect("leader is ready");
            kill_tree(child.id() as i32);
            let _ = child.wait();
            let (done, closed) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut rest = String::new();
                let _ = stdout.read_to_string(&mut rest);
                let _ = done.send(rest);
            });
            let rest = closed
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("a process forked during the tree kill survived it");
            assert_eq!(rest, "", "the leader ran after the tree kill began");
        }
    }

    /// A leader with no group of its own is not ended by the group kill,
    /// so it must not be left stopped either: it runs on to its own exit.
    #[test]
    fn a_leader_without_its_own_group_is_not_left_stopped() {
        let mut child = Command::new("sleep").arg("1").spawn().expect("spawn");
        let pid = child.id() as i32;
        assert!(!kill_tree(pid), "no group is led by a plain child");
        let (done, exited) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(child.wait().map(|status| status.success()).ok());
        });
        let exited = exited.recv_timeout(std::time::Duration::from_secs(10));
        if exited.is_err() {
            signal(pid, libc::SIGKILL);
        }
        assert_eq!(
            exited.ok().flatten(),
            Some(true),
            "the leader stayed stopped"
        );
    }

    /// A buffer that comes back full is not trusted: the listing grows it
    /// until every pid fits.
    #[cfg(target_os = "macos")]
    #[test]
    fn pid_listing_retries_when_the_buffer_fills() {
        let own = std::process::id() as libc::pid_t;
        let pids = list_all_pids(1);
        assert!(pids.len() > 1, "listing stopped at the first buffer");
        assert!(
            pids.contains(&own),
            "own pid missing from {} pids",
            pids.len()
        );
    }

    #[test]
    fn descendants_exclude_the_root_and_unrelated_processes() {
        let mut child = Command::new("sleep").arg("30").spawn().expect("spawn");
        let pid = child.id() as i32;
        let own = std::process::id() as i32;
        let found = descendants(own);
        assert!(found.contains(&pid), "a direct child is found: {found:?}");
        assert!(!found.contains(&own));
        assert!(descendants(pid).is_empty());
        let _ = child.kill();
        let _ = child.wait();
    }
}
