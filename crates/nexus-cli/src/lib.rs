//! Foreground task wrapper and UI-independent daemon client.
#[cfg(target_os = "linux")]
mod commands;

#[cfg(target_os = "linux")]
pub use commands::{dispatch, watch};
