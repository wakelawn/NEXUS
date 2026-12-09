//! Native window capabilities and shared placement geometry.
pub mod placement;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "windows")]
pub mod windows;
