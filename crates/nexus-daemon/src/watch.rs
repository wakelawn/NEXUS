//! Event-driven subscriptions, limited to four clients. Each subscriber has
//! one non-blocking wake channel; multiple changes coalesce into one snapshot.
use crate::server::Server;
use nexus_ipc::response;
use nexus_ipc::unix::write_frame;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::Mutex;

const WATCHERS: usize = 4;
const POLLIN: i16 = 1;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

unsafe extern "C" {
    fn poll(fds: *mut PollFd, count: usize, timeout: i32) -> i32;
}

#[derive(Default)]
pub struct Watchers {
    senders: Mutex<[Option<UnixStream>; WATCHERS]>,
}

impl Watchers {
    pub fn notify(&self) {
        if let Ok(senders) = self.senders.lock() {
            for mut sender in senders.iter().flatten() {
                let _ = sender.write(&[1]);
            }
        }
    }

    fn join(&self) -> io::Result<(Subscription<'_>, UnixStream)> {
        let mut senders = self
            .senders
            .lock()
            .map_err(|_| io::Error::other("subscription registry unavailable"))?;
        let index = senders
            .iter()
            .position(Option::is_none)
            .ok_or_else(|| io::Error::other("subscription capacity reached"))?;
        let (sender, receiver) = UnixStream::pair()?;
        sender.set_nonblocking(true)?;
        receiver.set_nonblocking(true)?;
        senders[index] = Some(sender);
        Ok((Subscription { list: self, index }, receiver))
    }
}

struct Subscription<'a> {
    list: &'a Watchers,
    index: usize,
}

impl Drop for Subscription<'_> {
    fn drop(&mut self) {
        if let Ok(mut senders) = self.list.senders.lock() {
            senders[self.index] = None;
        }
    }
}

pub fn watch(server: &Server, client: &UnixStream) -> io::Result<()> {
    let (_subscription, mut receiver) = match server.watchers.join() {
        Ok(subscription) => subscription,
        Err(error) => return write_frame(client, &response(false, &error.to_string())),
    };
    let mut poll_fds = [
        PollFd {
            fd: client.as_raw_fd(),
            events: POLLIN,
            revents: 0,
        },
        PollFd {
            fd: receiver.as_raw_fd(),
            events: POLLIN,
            revents: 0,
        },
    ];
    loop {
        let snapshot = {
            let tasks = server.registry()?;
            format!(
                "{}\n{}\n{}",
                tasks.active(),
                tasks.list(false)?,
                tasks
                    .list(true)
                    .unwrap_or_else(|_| "History unavailable\n".into())
            )
        };
        write_frame(client, &response(true, &snapshot))?;
        loop {
            // SAFETY: poll receives a writable array of two initialized Linux
            // pollfd records; both file descriptors remain open for the call.
            let result = unsafe { poll(poll_fds.as_mut_ptr(), poll_fds.len(), -1) };
            if result > 0 {
                break;
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
        if poll_fds[0].revents != 0 {
            // Watch connections are server-to-client after subscription.
            return Ok(());
        }
        let mut pending = [0; 4096];
        match receiver.read(&mut pending) {
            Ok(0) => return Ok(()),
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) => {}
            Err(error) => return Err(error),
        }
    }
}
