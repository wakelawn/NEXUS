//! In-memory review lifecycle and advice over typed operations. No transport
//! adapter, filesystem sandbox, or command execution lives in this crate.
mod broker;
mod policy;

pub use broker::{Broker, Decision, Key, ReviewStatus};
pub use policy::{Operation, Risk, classify};
