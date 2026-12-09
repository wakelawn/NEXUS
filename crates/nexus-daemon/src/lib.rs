//! Local task metadata service. It cannot launch commands or grant permissions.
#[cfg(target_os = "linux")]
mod server;
#[cfg(target_os = "linux")]
mod tasks;
#[cfg(target_os = "linux")]
mod watch;

#[cfg(target_os = "linux")]
pub use server::serve;
