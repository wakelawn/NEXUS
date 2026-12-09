//! Deterministic, in-memory fixtures. Approve once never executes anything.
use crate::state::{Decision, Island, Key, Review, ReviewStatus, Status, Task};
use nexus_security::{Broker, Operation, classify};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    Run,
    Review,
    Disconnect,
    Expire,
    Malformed,
    Blocked,
}

const RUN_STEPS: [u64; 5] = [0, 2, 4, 7, 10];

#[derive(Default)]
pub struct Demo {
    tasks: Vec<Task>,
    broker: Broker<Review>,
    review: Option<Key>,
    sequence: u64,
    scenario: Option<(Scenario, Duration)>,
    step: usize,
    notice: Option<(u64, Duration)>,
}

impl Demo {
    pub fn tasks(&self) -> &[Task] {
        &self.tasks
    }

    pub fn review(&self) -> Option<(&Review, Key, ReviewStatus, Duration)> {
        let key = self.review?;
        self.broker
            .review(key)
            .map(|(review, status, expiry)| (review, key, status, expiry))
    }

    pub fn start(&mut self, scenario: Scenario, now: Duration) {
        self.tasks.clear();
        if let Some(key) = self.review.take() {
            self.broker.discard(key);
        }
        self.notice = None;
        self.sequence += 1;
        self.step = 0;
        self.scenario = Some((scenario, now));
        self.advance(now);
    }

    pub fn advance(&mut self, now: Duration) {
        self.advance_scenario(now);
        self.broker.expire(now);
        if self.notice.is_some_and(|(_, expiry)| now >= expiry) {
            self.notice = None;
        }
    }

    fn advance_scenario(&mut self, now: Duration) {
        let Some((scenario, started)) = self.scenario else {
            return;
        };
        let elapsed = now.saturating_sub(started);
        if scenario == Scenario::Run {
            while let Some(second) = RUN_STEPS.get(self.step) {
                let at = Duration::from_secs(*second);
                if elapsed < at {
                    break;
                }
                self.run_step(started + at);
                self.step += 1;
            }
            if self.step == RUN_STEPS.len() {
                self.scenario = None;
            }
        } else if self.step == 0 {
            self.open_review(scenario, started);
            self.step = 1;
            if scenario != Scenario::Disconnect {
                self.scenario = None;
            }
        } else if elapsed >= Duration::from_secs(3) {
            if let Some(key) = self.review {
                self.broker.disconnect(key.session);
            }
            self.scenario = None;
        }
    }

    fn run_step(&mut self, at: Duration) {
        match self.step {
            0 => self.tasks.push(Task {
                id: self.sequence * 2,
                agent: "Codex mock",
                name: "Refactoring backend",
                status: Status::Running,
                progress: Some(15),
                started: at,
                finished: None,
            }),
            1 => self.tasks.push(Task {
                id: self.sequence * 2 + 1,
                agent: "Gemini mock",
                name: "Running test suite",
                status: Status::Running,
                progress: None,
                started: at,
                finished: None,
            }),
            2 => self.tasks[0].progress = Some(70),
            3 => {
                self.tasks[0].progress = Some(100);
                self.finish(0, Status::Succeeded, at);
            }
            4 => self.finish(1, Status::Failed(1), at),
            _ => {}
        }
    }

    fn finish(&mut self, index: usize, status: Status, at: Duration) {
        let task = &mut self.tasks[index];
        task.status = status;
        task.finished = Some(at);
        self.notice = Some((task.id, at + Duration::from_millis(2400)));
    }

    fn open_review(&mut self, scenario: Scenario, now: Duration) {
        let blocked = scenario == Scenario::Blocked;
        let malformed = scenario == Scenario::Malformed;
        let operation = match scenario {
            Scenario::Blocked => Operation::UnrestrictedGrant,
            Scenario::Malformed => Operation::Unverified,
            _ => Operation::StartWorkspaceProcess,
        };
        let (risk, risk_reason) = classify(operation);
        let review = Review {
            agent: "Claude mock",
            action: if malformed {
                "Unrecognized operation"
            } else if blocked {
                "Request unrestricted writes"
            } else {
                "Run a formatter"
            },
            arguments: if malformed {
                r#"{"argv":null}"#
            } else if blocked {
                r#"{"operation":"grant","filesystem":"unrestricted"}"#
            } else {
                r#"{"argv":["rustfmt","src/main.rs"]}"#
            },
            cwd: "/demo/backend-api",
            targets: if malformed {
                "Not verified"
            } else if blocked {
                "All filesystem paths"
            } else {
                "/demo/backend-api/src/main.rs"
            },
            scope: "Current request only",
            reason: if malformed {
                "No verified reason supplied."
            } else if blocked {
                "Fixture for an unrestricted grant."
            } else {
                "Format the source file before running the tests."
            },
            sandbox: "Workspace writes only · network off · no elevation",
            risk: risk.label(),
            risk_reason,
        };
        let expiry = now + Duration::from_secs(if scenario == Scenario::Expire { 3 } else { 30 });
        self.review = self
            .broker
            .receive(self.sequence, operation, expiry, now, review);
    }

    pub fn decide(&mut self, session: u64, id: u64, decision: Decision, now: Duration) -> bool {
        self.advance(now);
        let key = Key {
            session,
            request: id,
        };
        self.review == Some(key) && self.broker.decide(key, decision, now)
    }

    pub fn dismiss_review(&mut self) {
        if let Some((_, key, status, _)) = self.review()
            && status != ReviewStatus::Awaiting
        {
            self.broker.discard(key);
            self.review = None;
        }
    }

    pub fn island(&self, dashboard: bool) -> Island {
        if let Some((_, _, status, _)) = self.review() {
            return if status.locked() {
                Island::Locked
            } else {
                Island::Review
            };
        }
        if dashboard {
            return Island::Dashboard;
        }
        if let Some((id, _)) = self.notice
            && let Some(task) = self.tasks.iter().find(|task| task.id == id)
        {
            return match task.status {
                Status::Succeeded => Island::Success(id),
                Status::Failed(_) => Island::Error(id),
                Status::Running => Island::Active(id),
            };
        }
        let mut active = self
            .tasks
            .iter()
            .filter(|task| task.status == Status::Running);
        let Some(first) = active.next() else {
            return Island::Idle;
        };
        let more = active.count();
        if more == 0 {
            Island::Active(first.id)
        } else {
            Island::Multiple {
                primary: first.id,
                more,
            }
        }
    }

    pub fn next_update(&self, now: Duration) -> Option<Duration> {
        let event = self.scenario.and_then(|(scenario, start)| {
            let seconds = if scenario == Scenario::Run {
                *RUN_STEPS.get(self.step)?
            } else {
                3
            };
            Some(start + Duration::from_secs(seconds))
        });
        let review = self.review().and_then(|(_, _, status, expiry)| {
            (status == ReviewStatus::Awaiting).then_some(expiry)
        });
        let elapsed = self
            .tasks
            .iter()
            .filter(|task| task.status == Status::Running)
            .map(|task| task.started + Duration::from_secs(task.elapsed(now).as_secs() + 1))
            .min();
        [
            event,
            review,
            elapsed,
            self.notice.map(|(_, expiry)| expiry),
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_shows_activity_and_both_terminal_states() {
        let mut demo = Demo::default();
        assert_eq!(demo.island(false), Island::Idle);
        demo.start(Scenario::Run, Duration::ZERO);
        assert_eq!(demo.island(false), Island::Active(2));
        demo.advance(Duration::from_secs(2));
        assert_eq!(
            demo.island(false),
            Island::Multiple {
                primary: 2,
                more: 1
            }
        );
        demo.advance(Duration::from_secs(4));
        assert_eq!(demo.tasks()[0].progress, Some(70));
        assert_eq!(demo.tasks()[1].progress, None);
        demo.advance(Duration::from_secs(7));
        assert_eq!(demo.island(false), Island::Success(2));
        demo.advance(Duration::from_secs(10));
        assert_eq!(demo.island(false), Island::Error(3));
        demo.advance(Duration::from_secs(13));
        assert_eq!(demo.island(false), Island::Idle);
        assert_eq!(demo.island(true), Island::Dashboard);
        assert_eq!(demo.next_update(Duration::from_secs(13)), None);
    }

    #[test]
    fn late_wakeup_does_not_replay_expired_completion() {
        let mut demo = Demo::default();
        demo.start(Scenario::Run, Duration::ZERO);
        demo.advance(Duration::from_secs(60));
        assert_eq!(demo.island(false), Island::Idle);
        assert_eq!(
            demo.tasks()[0].elapsed(Duration::from_secs(60)),
            Duration::from_secs(7)
        );
        assert_eq!(demo.next_update(Duration::from_secs(60)), None);
    }

    #[test]
    fn denies_cross_session_replay_and_stale_requests() {
        let mut demo = Demo::default();
        demo.start(Scenario::Review, Duration::ZERO);
        assert!(!demo.decide(2, 1, Decision::ApproveOnce, Duration::ZERO));
        assert!(demo.decide(1, 1, Decision::Deny, Duration::ZERO));
        assert!(!demo.decide(1, 1, Decision::ApproveOnce, Duration::ZERO));
        demo.start(Scenario::Review, Duration::ZERO);
        assert!(!demo.decide(1, 1, Decision::ApproveOnce, Duration::ZERO));
        assert!(demo.decide(2, 2, Decision::ApproveOnce, Duration::ZERO));
        assert_eq!(demo.review().unwrap().2, ReviewStatus::Approved);
        assert!(!demo.decide(2, 2, Decision::ApproveOnce, Duration::ZERO));
    }

    #[test]
    fn approval_at_or_after_lock_is_rejected_even_without_ui_refresh() {
        for (scenario, status) in [
            (Scenario::Expire, ReviewStatus::Expired),
            (Scenario::Disconnect, ReviewStatus::Disconnected),
            (Scenario::Malformed, ReviewStatus::Invalid),
            (Scenario::Blocked, ReviewStatus::PolicyBlocked),
        ] {
            let mut demo = Demo::default();
            demo.start(scenario, Duration::ZERO);
            assert!(!demo.decide(1, 1, Decision::ApproveOnce, Duration::from_secs(3)));
            assert_eq!(demo.island(false), Island::Locked);
            assert_eq!(demo.review().unwrap().2, status);
        }
    }
}
