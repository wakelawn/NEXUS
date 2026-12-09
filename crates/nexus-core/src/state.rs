pub use nexus_security::{Decision, Key, ReviewStatus};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Running,
    Succeeded,
    Failed(i32),
}

pub struct Task {
    pub id: u64,
    pub agent: &'static str,
    pub name: &'static str,
    pub status: Status,
    pub progress: Option<u8>,
    pub started: Duration,
    pub finished: Option<Duration>,
}

impl Task {
    pub fn elapsed(&self, now: Duration) -> Duration {
        self.finished.unwrap_or(now).saturating_sub(self.started)
    }
}

pub struct Review {
    pub agent: &'static str,
    pub action: &'static str,
    pub arguments: &'static str,
    pub cwd: &'static str,
    pub targets: &'static str,
    pub scope: &'static str,
    pub reason: &'static str,
    pub sandbox: &'static str,
    pub risk: &'static str,
    pub risk_reason: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Island {
    Idle,
    Active(u64),
    Multiple { primary: u64, more: usize },
    Review,
    Dashboard,
    Success(u64),
    Error(u64),
    Locked,
    LiveIdle,
    LiveActive(usize),
    LiveOffline,
    LiveDashboard,
}
