//! Private OS-authenticated bridge. Runtime/service wiring follows the endpoint producer.
#![allow(dead_code)] // Intermediate producer; removed when runtime startup is connected in T5.
mod dispatch;
mod endpoint;
pub(in crate::runtime) mod io;
mod link;
pub(in crate::runtime) mod mux;
pub(crate) mod peer;
pub(in crate::runtime) mod realm;
pub(in crate::runtime) mod service;
#[cfg(test)]
mod service_tests;
mod stream;
mod summary;
