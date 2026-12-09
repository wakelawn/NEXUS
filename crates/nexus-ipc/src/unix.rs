//! Linux-only socket boundary. Authorization does not isolate malicious
//! processes that already have the same desktop user identity.
use crate::{MAX_FRAME, invalid};
use std::env;
use std::ffi::{c_int, c_void};
use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(2);
const SOL_SOCKET: c_int = 1;
const SO_PEERCRED: c_int = 17;

#[repr(C)]
struct Credentials {
    pid: i32,
    uid: u32,
    gid: u32,
}

unsafe extern "C" {
    fn geteuid() -> u32;
    fn getsockopt(
        fd: c_int,
        level: c_int,
        name: c_int,
        optval: *mut c_void,
        optlen: *mut u32,
    ) -> c_int;
}

pub fn uid() -> u32 {
    // SAFETY: geteuid takes no inputs and has no memory preconditions.
    unsafe { geteuid() }
}

pub fn runtime_path(create: bool) -> io::Result<PathBuf> {
    let path = match env::var_os("NEXUS_RUNTIME_DIR") {
        Some(path) => PathBuf::from(path),
        None => {
            let base = env::var_os("XDG_RUNTIME_DIR").ok_or_else(|| {
                invalid("XDG_RUNTIME_DIR is unset; set NEXUS_RUNTIME_DIR to a private path")
            })?;
            PathBuf::from(base).join("nexus")
        }
    };
    if !path.is_absolute()
        || path
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err(invalid(
            "runtime directory must be absolute and cannot traverse parents",
        ));
    }
    let parent = path
        .parent()
        .ok_or_else(|| invalid("missing runtime directory parent"))?;
    let parent_metadata = fs::metadata(parent)?;
    if !parent_metadata.is_dir()
        || parent_metadata.uid() != uid()
        || parent_metadata.mode() & 0o022 != 0
        || parent.canonicalize()?.as_path() != parent
    {
        return Err(invalid(
            "runtime parent must be owned by you, non-shared, and symlink-free",
        ));
    }
    if create {
        match fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.is_dir() || metadata.uid() != uid() || metadata.mode() & 0o777 != 0o700 {
        return Err(invalid(
            "runtime directory must be owned by you with mode 0700",
        ));
    }
    Ok(path)
}

pub fn socket_path(runtime: &Path) -> PathBuf {
    runtime.join("daemon.sock")
}

pub fn connect() -> io::Result<UnixStream> {
    let socket = socket_path(&runtime_path(false)?);
    let metadata = fs::symlink_metadata(&socket)?;
    if !metadata.file_type().is_socket() || metadata.uid() != uid() || metadata.mode() & 0o077 != 0
    {
        return Err(invalid(
            "daemon socket is not private or is not owned by you",
        ));
    }
    let stream = UnixStream::connect(socket)?;
    authenticate(&stream)?;
    Ok(stream)
}

pub fn authenticate(stream: &UnixStream) -> io::Result<()> {
    let mut peer = Credentials {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut length = size_of::<Credentials>() as u32;
    // SAFETY: SO_PEERCRED initializes a Linux ucred record. Both writable
    // pointers remain valid for the call, and the length names the full buffer.
    let result = unsafe {
        getsockopt(
            stream.as_raw_fd(),
            SOL_SOCKET,
            SO_PEERCRED,
            (&mut peer as *mut Credentials).cast(),
            &mut length,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    if peer.pid <= 0 || length as usize != size_of::<Credentials>() || peer.uid != uid() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

pub fn read_frame(stream: &UnixStream, wait_for_first_byte: bool) -> io::Result<Vec<u8>> {
    let mut header = [0; 4];
    if wait_for_first_byte {
        // A bounded number of authenticated leases may wait for their owner.
        // Once a frame starts, the ordinary whole-frame deadline applies.
        stream.set_read_timeout(None)?;
        let mut socket = stream;
        socket.read_exact(&mut header[..1])?;
    }
    let deadline = Instant::now() + DEADLINE;
    let offset = usize::from(wait_for_first_byte);
    read_until(stream, &mut header[offset..], deadline)?;
    let length = u32::from_be_bytes(header) as usize;
    if !(2..=MAX_FRAME).contains(&length) {
        return Err(invalid("invalid frame length"));
    }
    let mut bytes = vec![0; length];
    read_until(stream, &mut bytes, deadline)?;
    Ok(bytes)
}

fn read_until(mut stream: &UnixStream, mut buffer: &mut [u8], deadline: Instant) -> io::Result<()> {
    while !buffer.is_empty() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(remaining))?;
        match stream.read(buffer) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(count) => buffer = &mut buffer[count..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub fn write_frame(mut stream: &UnixStream, bytes: &[u8]) -> io::Result<()> {
    if !(2..=MAX_FRAME).contains(&bytes.len()) {
        return Err(invalid("invalid frame length"));
    }
    stream.set_write_timeout(Some(DEADLINE))?;
    stream.write_all(&(bytes.len() as u32).to_be_bytes())?;
    stream.write_all(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_frame_size_before_allocating() {
        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(&u32::MAX.to_be_bytes()).unwrap();
        assert_eq!(
            read_frame(&reader, false).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
