use crate::policy::{Operation, Risk, classify};
use std::collections::BTreeMap;
use std::time::Duration;

const MAX_REVIEWS: usize = 32;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Key {
    pub session: u64,
    pub request: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    ApproveOnce,
    Deny,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewStatus {
    Awaiting,
    Approved,
    Denied,
    Expired,
    Disconnected,
    Invalid,
    PolicyBlocked,
}

impl ReviewStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Awaiting => "Awaiting your decision",
            Self::Approved => "Approved once",
            Self::Denied => "Denied",
            Self::Expired => "Request expired",
            Self::Disconnected => "Session disconnected",
            Self::Invalid => "Request could not be verified",
            Self::PolicyBlocked => "Blocked by Strict policy",
        }
    }

    pub fn locked(self) -> bool {
        matches!(
            self,
            Self::Expired | Self::Disconnected | Self::Invalid | Self::PolicyBlocked
        )
    }
}

struct Record<T> {
    payload: T,
    status: ReviewStatus,
    expires: Duration,
}

/// Each instance owns its key namespace; never deserialize it or recover a
/// pending authorization after restart. Key IDs are assigned on registration,
/// not taken from an upstream string. The caller owns transport enrollment
/// and must cancel the session before releasing the authenticated connection.
pub struct Broker<T> {
    sequence: u64,
    records: BTreeMap<Key, Record<T>>,
}

impl<T> Default for Broker<T> {
    fn default() -> Self {
        Self {
            sequence: 0,
            records: BTreeMap::new(),
        }
    }
}

impl<T> Broker<T> {
    pub fn receive(
        &mut self,
        session: u64,
        operation: Operation,
        expires: Duration,
        now: Duration,
        payload: T,
    ) -> Option<Key> {
        if session == 0 || self.records.len() >= MAX_REVIEWS {
            return None;
        }
        self.sequence = self.sequence.checked_add(1)?;
        let key = Key {
            session,
            request: self.sequence,
        };
        let status = match classify(operation).0 {
            Risk::Unverified => ReviewStatus::Invalid,
            Risk::Critical => ReviewStatus::PolicyBlocked,
            _ if now >= expires => ReviewStatus::Expired,
            _ => ReviewStatus::Awaiting,
        };
        self.records.insert(
            key,
            Record {
                payload,
                status,
                expires,
            },
        );
        Some(key)
    }

    pub fn review(&self, key: Key) -> Option<(&T, ReviewStatus, Duration)> {
        self.records
            .get(&key)
            .map(|record| (&record.payload, record.status, record.expires))
    }

    pub fn expire(&mut self, now: Duration) {
        for record in self.records.values_mut() {
            if record.status == ReviewStatus::Awaiting && now >= record.expires {
                record.status = ReviewStatus::Expired;
            }
        }
    }

    pub fn disconnect(&mut self, session: u64) {
        for (key, record) in &mut self.records {
            if key.session == session && record.status == ReviewStatus::Awaiting {
                record.status = ReviewStatus::Disconnected;
            }
        }
    }

    pub fn decide(&mut self, key: Key, decision: Decision, now: Duration) -> bool {
        self.expire(now);
        let Some(record) = self.records.get_mut(&key) else {
            return false;
        };
        if record.status != ReviewStatus::Awaiting {
            return false;
        }
        record.status = match decision {
            Decision::ApproveOnce => ReviewStatus::Approved,
            Decision::Deny => ReviewStatus::Denied,
        };
        true
    }

    pub fn discard(&mut self, key: Key) {
        self.records.remove(&key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identities_and_original_operations_stay_bound() {
        let mut broker = Broker::default();
        let expiry = Duration::from_secs(3);
        let first = broker
            .receive(
                1,
                Operation::WorkspaceWrite,
                expiry,
                Duration::ZERO,
                "first",
            )
            .unwrap();
        let second = broker
            .receive(
                2,
                Operation::WorkspaceWrite,
                expiry,
                Duration::ZERO,
                "second",
            )
            .unwrap();
        let wrong = Key {
            session: second.session,
            request: first.request,
        };
        assert!(!broker.decide(wrong, Decision::ApproveOnce, Duration::ZERO));
        assert!(broker.decide(first, Decision::Deny, Duration::ZERO));
        assert!(!broker.decide(first, Decision::ApproveOnce, Duration::ZERO));
        assert_eq!(broker.review(first).unwrap().0, &"first");
        broker.discard(first);
        assert!(!broker.decide(first, Decision::ApproveOnce, Duration::ZERO));
        assert!(!broker.decide(second, Decision::ApproveOnce, expiry));
        assert_eq!(broker.review(second).unwrap().1, ReviewStatus::Expired);
    }

    #[test]
    fn policy_disconnect_and_invalid_operations_fail_closed() {
        let mut broker = Broker::default();
        let now = Duration::ZERO;
        let expiry = Duration::from_secs(1);
        let critical = broker
            .receive(1, Operation::UnrestrictedGrant, expiry, now, ())
            .unwrap();
        let invalid = broker
            .receive(1, Operation::Unverified, expiry, now, ())
            .unwrap();
        let disconnected = broker
            .receive(1, Operation::WorkspaceRead, expiry, now, ())
            .unwrap();
        broker.disconnect(1);
        for key in [critical, invalid, disconnected] {
            assert!(!broker.decide(key, Decision::ApproveOnce, now));
            assert!(broker.review(key).unwrap().1.locked());
        }
    }
}
