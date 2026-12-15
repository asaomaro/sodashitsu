//! Native client for the current terminal projection stream.
#![forbid(unsafe_code)]

#[cfg(target_os = "linux")]
pub mod clipboard;
pub mod connection;
#[cfg(target_os = "linux")]
pub mod file_source;
#[cfg(target_os = "linux")]
mod graphics;
#[cfg(target_os = "linux")]
mod input;
#[cfg(target_os = "linux")]
mod interactive;
mod navigation;
#[cfg(target_os = "linux")]
mod notify;
pub mod projection;
pub mod screen;
pub(crate) mod scrollback;
#[cfg(target_os = "linux")]
mod tab_layout;
#[cfg(target_os = "linux")]
mod tty;
#[cfg(target_os = "linux")]
pub mod view;
