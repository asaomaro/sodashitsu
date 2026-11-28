//! A local file received for one authenticated management connection and live terminal.
mod ingress;
mod storage;

#[cfg(test)]
pub(super) use ingress::PauseAt;
pub(super) use ingress::{
    Broker, Completion, Failure, RemoteOwner, Saved, Stop, StreamInput, StreamingSave,
};
pub(super) const PART_BYTES: usize = storage::CHUNK_BYTES;
