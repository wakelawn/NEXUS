//! SQLite metadata storage. Never stores process arguments, prompts or tokens.
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{Completion, History, task_name};
