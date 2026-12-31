//! Native client for the current terminal projection stream.
#![cfg_attr(not(windows), forbid(unsafe_code))]

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod clipboard;
pub mod connection;
#[cfg(target_os = "linux")]
pub mod file_source;
#[cfg(windows)]
#[path = "file_source_windows.rs"]
pub mod file_source;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod graphics;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod input;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod interactive;
mod navigation;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod notify;
pub mod projection;
pub mod screen;
pub(crate) mod scrollback;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod tab_layout;
#[cfg(target_os = "linux")]
mod tty;
#[cfg(windows)]
#[path = "tty_windows.rs"]
mod tty;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod view;
