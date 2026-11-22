//! Native client for the current terminal projection stream.
#![forbid(unsafe_code)]

pub mod connection;
pub mod projection;
pub mod screen;
#[cfg(target_os = "linux")]
mod tty;
#[cfg(target_os = "linux")]
pub mod view;
