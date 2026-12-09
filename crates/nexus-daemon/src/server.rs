use crate::tasks::Registry;
use crate::watch::{Watchers, watch};
use nexus_ipc::unix::{authenticate, read_frame, runtime_path, socket_path, uid, write_frame};
use nexus_ipc::{Op, decode_request, invalid, response};
use nexus_storage::History;
use std::fs::{self, File, Permissions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::{
    fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    net::{UnixListener, UnixStream},
};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::thread;

const LOCK_EXCLUSIVE_NONBLOCKING: i32 = 2 | 4;
const CONNECTIONS: usize = 24;
const LEASES: usize = 8;

unsafe extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
    fn setsid() -> i32;
}

pub(crate) struct Server {
    registry: Mutex<Registry>,
    clients: AtomicUsize,
    leases: AtomicUsize,
    exit_ready: AtomicBool,
    pub(crate) watchers: Watchers,
}

impl Server {
    pub(crate) fn registry(&self) -> io::Result<MutexGuard<'_, Registry>> {
        self.registry
            .lock()
            .map_err(|_| io::Error::other("task registry unavailable"))
    }
}

struct Slot<'a>(&'a AtomicUsize);

impl<'a> Slot<'a> {
    fn acquire(counter: &'a AtomicUsize, limit: usize) -> Option<Self> {
        let slot = Self(counter);
        (counter.fetch_add(1, Ordering::AcqRel) < limit).then_some(slot)
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

struct SocketCleanup(PathBuf);

impl Drop for SocketCleanup {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn lock(runtime: &Path) -> io::Result<File> {
    let path = runtime.join("daemon.lock");
    match fs::symlink_metadata(&path) {
        Ok(meta) if !meta.is_file() || meta.uid() != uid() || meta.mode() & 0o077 != 0 => {
            return Err(invalid("daemon lock is not a private regular file"));
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .open(path)?;
    // SAFETY: the file descriptor is owned by lock and lives through serve().
    if unsafe { flock(lock.as_raw_fd(), LOCK_EXCLUSIVE_NONBLOCKING) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(lock)
}

pub fn serve(detach: bool) -> io::Result<()> {
    if uid() == 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "do not run NEXUS as root",
        ));
    }
    // SAFETY: setsid has no pointer arguments. The detached child runs a
    // fresh program, not a pre-exec closure in a multithreaded process.
    if detach && unsafe { setsid() } < 0 {
        return Err(io::Error::last_os_error());
    }
    let runtime = runtime_path(true)?;
    let _lock = lock(&runtime)?;
    let path = socket_path(&runtime);
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_socket() && meta.uid() == uid() => {
            fs::remove_file(&path)?;
        }
        Ok(_) => return Err(invalid("refusing to replace a non-socket runtime entry")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let registry = Registry::new(History::open()?);
    let listener = UnixListener::bind(&path)?;
    let _cleanup = SocketCleanup(path.clone());
    fs::set_permissions(&path, Permissions::from_mode(0o600))?;
    let server = Arc::new(Server {
        registry: Mutex::new(registry),
        clients: AtomicUsize::new(0),
        leases: AtomicUsize::new(0),
        exit_ready: AtomicBool::new(false),
        watchers: Watchers::default(),
    });
    for connection in listener.incoming() {
        let stream = match connection {
            Ok(stream) => stream,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        if server.exit_ready.load(Ordering::Acquire) {
            break;
        }
        if authenticate(&stream).is_err() {
            continue;
        }
        let Some(slot) = Slot::acquire(&server.clients, CONNECTIONS) else {
            continue;
        };
        let server = Arc::clone(&server);
        let path = path.clone();
        // Transfer the reservation to the worker even if the thread fails to spawn.
        std::mem::forget(slot);
        let on_error = Arc::clone(&server);
        if thread::Builder::new()
            .name("nexus-ipc".into())
            .spawn(move || {
                let _slot = Slot(&server.clients);
                let _ = handle(&server, &stream, &path);
            })
            .is_err()
        {
            on_error.clients.fetch_sub(1, Ordering::Release);
        }
    }
    Ok(())
}

fn handle(server: &Server, stream: &UnixStream, path: &Path) -> io::Result<()> {
    let bytes = read_frame(stream, false)?;
    let (op, data) = decode_request(&bytes)?;
    if op == Op::Watch && data.is_empty() {
        return watch(server, stream);
    }
    if op == Op::Track {
        return track(server, stream, data);
    }
    let result = {
        let mut tasks = server.registry()?;
        match op {
            Op::Status if data.is_empty() => {
                Ok(format!("running · {} active task(s)", tasks.active()))
            }
            Op::Tasks if data.is_empty() => tasks.list(false),
            Op::History if data.is_empty() => tasks.list(true),
            Op::ClearHistory if data.is_empty() => {
                tasks.clear_history().map(|()| "history cleared".into())
            }
            Op::Stop if data.is_empty() && tasks.active() == 0 => {
                tasks.stopping = true;
                Ok("stopped".into())
            }
            Op::Stop if data.is_empty() => Err(io::Error::other(
                "complete active tasks before stopping the daemon",
            )),
            Op::Create => tasks.create(data, false).map(|(_, handle)| handle),
            Op::Progress | Op::Complete => tasks
                .update(data, op == Op::Complete)
                .map(|()| "updated".into()),
            _ => Err(invalid("unexpected operation or payload")),
        }
    };
    if op == Op::Complete
        || (result.is_ok() && matches!(op, Op::Create | Op::Progress | Op::ClearHistory))
    {
        server.watchers.notify();
    }
    let stop = op == Op::Stop && result.is_ok();
    let written = reply(stream, result);
    if stop {
        server.exit_ready.store(true, Ordering::Release);
        // Wake the blocking accept loop after writing the stop response.
        let _ = UnixStream::connect(path);
    }
    written
}

fn track(server: &Server, stream: &UnixStream, name: &[u8]) -> io::Result<()> {
    let Some(_slot) = Slot::acquire(&server.leases, LEASES) else {
        return reply(
            stream,
            Err(io::Error::other("managed task capacity reached")),
        );
    };
    let created = server.registry()?.create(name, true);
    let (id, handle) = match created {
        Ok(task) => task,
        Err(error) => return reply(stream, Err(error)),
    };
    server.watchers.notify();
    let result = (|| {
        reply(stream, Ok(handle))?;
        loop {
            let bytes = read_frame(stream, true)?;
            match decode_request(&bytes)? {
                (Op::Pid, payload) => {
                    let bytes: [u8; 4] = payload
                        .try_into()
                        .map_err(|_| invalid("invalid PID length"))?;
                    server
                        .registry()?
                        .set_managed_pid(id, u32::from_be_bytes(bytes))?;
                    server.watchers.notify();
                }
                (Op::Finish, payload) => {
                    let bytes: [u8; 4] = payload
                        .try_into()
                        .map_err(|_| invalid("invalid exit status length"))?;
                    let code = i32::from_be_bytes(bytes);
                    return u8::try_from(code).map_err(|_| invalid("invalid exit status"));
                }
                _ => return Err(invalid("invalid lease message")),
            }
        }
    })();
    let saved = server
        .registry()?
        .finish_lease(id, result.as_ref().ok().copied());
    server.watchers.notify();
    reply(stream, result.and(saved).map(|()| "recorded".into()))
}

fn reply(stream: &UnixStream, result: io::Result<String>) -> io::Result<()> {
    match result {
        Ok(message) => write_frame(stream, &response(true, &message)),
        Err(error) => write_frame(stream, &response(false, &error.to_string())),
    }
}
