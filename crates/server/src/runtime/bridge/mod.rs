//! Private OS-authenticated bridge, owned by the actual server startup and drain.
mod dispatch;
pub(in crate::runtime) use dispatch::path_allowed;
mod endpoint;
#[cfg(target_os = "linux")]
mod graph_agent;
pub(in crate::runtime) mod io;
mod link;
pub(in crate::runtime) mod local_tui;
pub(in crate::runtime) mod mux;
pub(crate) mod peer;
pub(in crate::runtime) mod realm;
pub(in crate::runtime) mod service;
#[cfg(test)]
mod service_tests;
pub(super) mod stdio;
pub(in crate::runtime) mod stream;
mod summary;
#[cfg(test)]
pub(in crate::runtime) mod test_client;
