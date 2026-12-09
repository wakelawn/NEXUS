//! Bridges a blocking Unix subscription to GTK's main loop without polling.
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::thread;

pub enum Snapshot {
    Connecting,
    Connected {
        count: usize,
        active: String,
        history: String,
    },
    Disconnected(String),
}

pub struct Feed {
    reader: UnixStream,
    latest: Arc<Mutex<Option<Snapshot>>>,
    pub current: Snapshot,
    pub source: Option<u32>,
}

impl Feed {
    pub fn start() -> io::Result<Self> {
        let (mut writer, reader) = UnixStream::pair()?;
        writer.set_nonblocking(true)?;
        reader.set_nonblocking(true)?;
        let latest = Arc::new(Mutex::new(None));
        let inbox = Arc::clone(&latest);
        thread::Builder::new()
            .name("nexus-subscription".into())
            .spawn(move || {
                let mut notify = |snapshot| {
                    if let Ok(mut latest) = inbox.lock() {
                        *latest = Some(snapshot);
                        let _ = writer.write(&[1]);
                    }
                };
                let result = nexus_cli::watch(|count, active, history| {
                    notify(Snapshot::Connected {
                        count,
                        active: active.into(),
                        history: history.into(),
                    });
                });
                if let Err(error) = result {
                    notify(Snapshot::Disconnected(error.to_string()));
                }
            })?;
        Ok(Self {
            reader,
            latest,
            current: Snapshot::Connecting,
            source: None,
        })
    }

    pub fn fd(&self) -> i32 {
        self.reader.as_raw_fd()
    }

    pub fn drain(&mut self) -> bool {
        let mut wake = [0; 4096];
        let keep = match self.reader.read(&mut wake) {
            Ok(count) => count != 0,
            Err(error) => matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ),
        };
        if let Ok(mut latest) = self.latest.lock()
            && let Some(snapshot) = latest.take()
        {
            self.current = snapshot;
        }
        keep
    }
}
