#![cfg(target_os = "linux")]

use std::fs::{self, DirBuilder};
use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct Fixture {
    root: PathBuf,
    daemon: Child,
}

impl Fixture {
    fn start() -> Self {
        let work = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tooling");
        fs::create_dir_all(&work).unwrap();
        let work = work.canonicalize().unwrap();
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = work.join(format!("ipc-test-{}-{nonce}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&root).unwrap();
        let mut command = Self::command(&root);
        let daemon = command
            .args(["start", "--foreground"])
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let fixture = Self { root, daemon };
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if fixture.status() {
                return fixture;
            }
            assert!(Instant::now() < deadline, "test daemon did not start");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn command(root: &Path) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_nexus"));
        command
            .env("NEXUS_RUNTIME_DIR", root.join("runtime"))
            .env("NEXUS_STATE_DIR", root.join("state"))
            .env("NEXUS_HISTORY", "off");
        command
    }

    fn status(&self) -> bool {
        Self::command(&self.root)
            .arg("status")
            .output()
            .unwrap()
            .status
            .success()
    }

    fn connect(&self) -> UnixStream {
        let stream = UnixStream::connect(self.root.join("runtime/daemon.sock")).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        stream
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let stopped = Self::command(&self.root)
            .arg("stop")
            .output()
            .is_ok_and(|out| out.status.success());
        if !stopped {
            let _ = self.daemon.kill();
        }
        let _ = self.daemon.wait();
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn rejects_malformed_local_frames_and_recovers() {
    let fixture = Fixture::start();
    for bytes in [
        &[255, 255, 255, 255][..], // Oversize frame length.
        &[0, 0, 0, 2, 255, 1][..], // Incompatible protocol version.
        &[0, 0, 0, 2, 1, 255][..], // Unknown operation.
    ] {
        let mut stream = fixture.connect();
        stream.write_all(bytes).unwrap();
        assert_eq!(stream.read(&mut [0; 1]).unwrap(), 0);
        assert!(fixture.status(), "daemon stopped after malformed input");
    }

    let mut stalled = fixture.connect();
    stalled.write_all(&[0]).unwrap();
    assert!(
        fixture.status(),
        "a partially delivered frame blocked other clients"
    );
    assert_eq!(stalled.read(&mut [0; 1]).unwrap(), 0);
    assert!(fixture.status(), "daemon stopped after the frame deadline");
    assert!(
        !fixture.root.join("state").exists(),
        "disabled history wrote to disk"
    );
}
