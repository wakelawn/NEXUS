use nexus_ipc::invalid;
use nexus_storage::{Completion, History, task_name};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read};
use std::time::Instant;

const CAPACITY: usize = 64;

struct Task {
    id: u64,
    token: u128,
    name: String,
    since: Instant,
    pid: Option<u32>,
    progress: Option<u8>,
    managed: bool,
}

pub struct Registry {
    history: History,
    recent: VecDeque<Completion>,
    tasks: VecDeque<Task>,
    next_id: u64,
    pub stopping: bool,
}

impl Registry {
    pub fn new(history: History) -> Self {
        Self {
            history,
            recent: VecDeque::new(),
            tasks: VecDeque::new(),
            next_id: 0,
            stopping: false,
        }
    }

    pub fn active(&self) -> usize {
        self.tasks.len()
    }

    pub fn create(&mut self, data: &[u8], managed: bool) -> io::Result<(u64, String)> {
        if self.stopping {
            return Err(io::Error::other("daemon is stopping"));
        }
        let name = task_name(data)?;
        let mut secret = [0; 16];
        if !managed {
            File::open("/dev/urandom")?.read_exact(&mut secret)?;
        }
        if self.tasks.len() == CAPACITY {
            return Err(io::Error::other("task capacity reached"));
        }
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| io::Error::other("task IDs exhausted"))?;
        let id = self.next_id;
        let token = u128::from_ne_bytes(secret);
        self.tasks.push_back(Task {
            id,
            token,
            name: name.into(),
            since: Instant::now(),
            pid: None,
            progress: None,
            managed,
        });
        let handle = if managed {
            id.to_string()
        } else {
            format!("{id}:{token:032x}")
        };
        Ok((id, handle))
    }

    pub fn set_managed_pid(&mut self, id: u64, pid: u32) -> io::Result<()> {
        let task = self
            .tasks
            .iter_mut()
            .find(|task| task.id == id && task.managed)
            .ok_or_else(|| invalid("unknown lease"))?;
        if pid == 0 || task.pid.is_some() {
            return Err(invalid("invalid or duplicate PID"));
        }
        task.pid = Some(pid);
        Ok(())
    }

    pub fn finish_lease(&mut self, id: u64, exit: Option<u8>) -> io::Result<()> {
        let index = self
            .tasks
            .iter()
            .position(|task| task.id == id && task.managed)
            .ok_or_else(|| invalid("unknown lease"))?;
        self.finish(index, exit)
    }

    fn finish(&mut self, index: usize, exit: Option<u8>) -> io::Result<()> {
        let task = self
            .tasks
            .remove(index)
            .ok_or_else(|| invalid("unknown task"))?;
        let completion = Completion {
            name: task.name,
            exit,
            elapsed_seconds: task.since.elapsed().as_secs(),
        };
        match self.history {
            History::Memory => {
                self.recent.push_front(completion);
                self.recent.truncate(CAPACITY);
                Ok(())
            }
            _ => self.history.append(&completion),
        }
    }

    pub fn clear_history(&mut self) -> io::Result<()> {
        self.history.clear()?;
        self.recent.clear();
        Ok(())
    }

    pub fn update(&mut self, data: &[u8], complete: bool) -> io::Result<()> {
        let payload = std::str::from_utf8(data).map_err(|_| invalid("invalid task handle"))?;
        let (handle, progress) = if complete {
            (payload, None)
        } else {
            let (handle, number) = payload
                .split_once(' ')
                .ok_or_else(|| invalid("missing progress value"))?;
            let number = number
                .parse::<u8>()
                .map_err(|_| invalid("invalid progress value"))?;
            if number > 100 {
                return Err(invalid("progress must be 0–100"));
            }
            (handle, Some(number))
        };
        let (id, token) = handle
            .split_once(':')
            .ok_or_else(|| invalid("missing owner token"))?;
        let id = id.parse::<u64>().map_err(|_| invalid("invalid task ID"))?;
        if token.len() != 32 {
            return Err(invalid("invalid owner token"));
        }
        let token = u128::from_str_radix(token, 16).map_err(|_| invalid("invalid owner token"))?;
        let index = self
            .tasks
            .iter()
            .position(|task| task.id == id && task.token == token && !task.managed)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "invalid or resolved task handle",
                )
            })?;
        if complete {
            self.finish(index, Some(0))
        } else {
            self.tasks[index].progress = progress;
            Ok(())
        }
    }

    pub fn list(&self, history: bool) -> io::Result<String> {
        let mut result = String::new();
        if history {
            let rows = match self.history {
                History::Memory => self.recent.iter().cloned().collect(),
                _ => self.history.list()?,
            };
            for row in rows {
                let state = row.exit.map_or_else(
                    || "launcher disconnected; result unknown".into(),
                    |code| format!("exit={code}"),
                );
                let _ = writeln!(result, "{}  [{state}; {}s]", row.name, row.elapsed_seconds);
            }
            return Ok(result);
        }
        for task in self.tasks.iter().rev() {
            let elapsed = task.since.elapsed().as_secs();
            let _ = write!(result, "{}  {}  [running; {elapsed}s", task.id, task.name);
            if let Some(pid) = task.pid {
                let _ = write!(result, "; pid={pid}");
            }
            if let Some(progress) = task.progress {
                let _ = write!(result, "; {progress}%");
            }
            result.push_str("]\n");
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_updates_require_the_exact_owner_token_and_cannot_replay() {
        let mut tasks = Registry::new(History::Memory);
        let (_, first) = tasks.create(b"compile", false).unwrap();
        let (_, second) = tasks.create(b"test", false).unwrap();
        let token = first.split_once(':').unwrap().1;
        assert!(
            tasks
                .update(format!("2:{token} 99").as_bytes(), false)
                .is_err()
        );
        assert!(
            tasks
                .update(format!("{first} 101").as_bytes(), false)
                .is_err()
        );
        tasks
            .update(format!("{first} 50").as_bytes(), false)
            .unwrap();
        assert!(tasks.list(false).unwrap().contains("50%"));
        tasks.update(first.as_bytes(), true).unwrap();
        assert!(tasks.update(first.as_bytes(), true).is_err());
        assert!(!tasks.list(false).unwrap().contains(&second));
        assert!(!tasks.list(true).unwrap().contains(&first));
    }

    #[test]
    fn rejects_terminal_injection_as_registration_metadata() {
        let mut tasks = Registry::new(History::Memory);
        assert!(tasks.create(b"\x1b[2J", false).is_err());
        assert!(
            tasks
                .create("code\u{202e} spoof".as_bytes(), false)
                .is_err()
        );
        assert_eq!(tasks.active(), 0);
    }
}
