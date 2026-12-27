//! Keep operator values out of the long-lived macOS host's exec environment.
//! An anonymous socket carries the original bytes across an in-place exec.
//! The new image starts with only the descriptor number. Environment filtering
//! for every child remains the responsibility of the normal spawn paths.

use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::{ffi::OsStrExt, net::UnixStream, process::CommandExt};

const HANDOFF: &str = "KRANZ_LAUNCH_FD";
const LIMIT: usize = 1024 * 1024;

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid launch environment (unset KRANZ_LAUNCH_FD before starting Kranz)",
    )
}

fn channel(bytes: &[u8]) -> io::Result<UnixStream> {
    let (mut writer, reader) = UnixStream::pair()?;
    // There is no concurrent reader. Fail closed rather than block if the
    // kernel cannot buffer this environment in full.
    writer.set_nonblocking(true)?;
    if bytes.len() > LIMIT {
        return Err(invalid());
    }
    let capacity = bytes.len().max(65536) as libc::c_int;
    for (stream, option) in [(&writer, libc::SO_SNDBUF), (&reader, libc::SO_RCVBUF)] {
        // SAFETY: live socket and an integer option of precisely the given size.
        if unsafe {
            libc::setsockopt(
                stream.as_raw_fd(),
                libc::SOL_SOCKET,
                option,
                std::ptr::from_ref(&capacity).cast(),
                std::mem::size_of_val(&capacity) as libc::socklen_t,
            )
        } < 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    writer.write_all(bytes)?;
    drop(writer);
    Ok(reader)
}

fn receive(fd: libc::c_int) -> io::Result<Vec<u8>> {
    if fd < 3 {
        return Err(invalid());
    }
    // SAFETY: duplicate first so an invalid descriptor is rejected before
    // taking ownership. No other code in this process has seen this socket.
    let owned = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 3) };
    if owned < 0 {
        return Err(invalid());
    }
    // SAFETY: fcntl returned a new owned descriptor.
    let socket = unsafe { UnixStream::from_raw_fd(owned) };
    socket.local_addr().map_err(|_| invalid())?;
    // SAFETY: the handoff descriptor is reserved for startup.
    unsafe { libc::close(fd) };
    socket.set_nonblocking(true)?;
    let mut bytes = Vec::new();
    socket.take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT || !bytes.ends_with(&[0]) {
        return Err(invalid());
    }
    Ok(bytes)
}

/// Call at executable entry before interpreting configuration or spawning
/// children. On the first pass this replaces the current process image.
///
/// # Safety
/// This must run before any other threads can access the environment.
pub unsafe fn initialize() -> io::Result<()> {
    if let Some(value) = std::env::var_os(HANDOFF) {
        // CoreFoundation synthesizes this key before main, even under env -i.
        if std::env::vars_os().any(|(key, _)| key != HANDOFF && key != "__CF_USER_TEXT_ENCODING") {
            return Err(invalid());
        }
        let fd = value
            .to_str()
            .and_then(|v| v.parse().ok())
            .ok_or_else(invalid)?;
        let data = receive(fd)?;
        unsafe extern "C" {
            fn pthread_is_threaded_np() -> libc::c_int;
        }
        // SAFETY: macOS pthread.h declares this zero-argument query. A
        // linked framework may have started a thread before main.
        if unsafe { pthread_is_threaded_np() } != 0 {
            return Err(io::Error::other(
                "cannot restore the environment after thread startup",
            ));
        }
        std::env::remove_var(HANDOFF);
        for pair in data[..data.len() - 1].split(|c| *c == 0) {
            let split = pair
                .iter()
                .position(|c| *c == b'=')
                .filter(|i| *i > 0)
                .ok_or_else(invalid)?;
            let key = OsStr::from_bytes(&pair[..split]);
            if key == HANDOFF {
                return Err(invalid());
            }
            std::env::set_var(key, OsStr::from_bytes(&pair[split + 1..]));
        }
        return Ok(());
    }
    let mut bytes = Vec::new();
    for (k, v) in std::env::vars_os() {
        bytes.extend_from_slice(k.as_bytes());
        bytes.push(b'=');
        bytes.extend_from_slice(v.as_bytes());
        bytes.push(0);
    }
    if bytes.is_empty() {
        return Ok(());
    }
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command.args(std::env::args_os().skip(1)).env_clear();
    let socket = channel(&bytes).map_err(|error| {
        if error.kind() == io::ErrorKind::WouldBlock || error.raw_os_error() == Some(libc::ENOBUFS)
        {
            io::Error::other("cannot buffer launch environment, reduce inherited variables")
        } else {
            error
        }
    })?;
    // SAFETY: duplicate the anonymous reader above the standard streams
    // without CLOEXEC, only for the immediately following trusted re-exec.
    let fd = unsafe { libc::fcntl(socket.as_raw_fd(), libc::F_DUPFD, 3) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let error = command.env(HANDOFF, fd.to_string()).exec();
    // SAFETY: exec failed. We still own the duplicate.
    unsafe { libc::close(fd) };
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::IntoRawFd;

    /// `channel` drops its writer, but a child another test thread forked
    /// before that drop holds a copy until it execs, and until then the
    /// non-blocking `receive` sees `WouldBlock` in place of end of file. The
    /// real handoff has no such sibling: it runs before any thread exists.
    fn wait_for_writer_close(fd: libc::c_int) {
        let mut poll = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while poll.revents & libc::POLLHUP == 0 {
            assert!(std::time::Instant::now() < deadline, "writer never closed");
            // SAFETY: one live pollfd, and the count matches.
            unsafe { libc::poll(&mut poll, 1, 100) };
        }
    }

    #[test]
    fn launch_channel_preserves_non_utf8_empty_and_long_values() {
        let mut payload = b"A=\xff\0B=\0C=a=b\0D=".to_vec();
        payload.extend(vec![b'x'; 48000]);
        payload.push(0);
        let fd = channel(&payload).unwrap().into_raw_fd();
        wait_for_writer_close(fd);
        assert_eq!(receive(fd).unwrap(), payload);
    }

    #[test]
    fn launch_channel_refuses_invalid_frames_and_standard_descriptors() {
        assert!(receive(0).is_err());
        assert!(receive(channel(b"truncated").unwrap().into_raw_fd()).is_err());
        assert!(channel(&vec![0; LIMIT + 1]).is_err());
    }
}
