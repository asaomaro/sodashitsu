//! A local file received for one authenticated management connection and live terminal.
mod ingress;
mod storage;

#[cfg(test)]
pub(super) use ingress::PauseAt;
pub(super) use ingress::{Broker, Failure};
