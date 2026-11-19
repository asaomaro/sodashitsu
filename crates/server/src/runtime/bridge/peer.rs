use super::{
    super::{Error, Result},
    endpoint::RootSnapshot,
};
use std::sync::{
    Arc, Weak,
    atomic::{AtomicBool, Ordering},
};
use tokio::net::UnixStream;
use uuid::Uuid;
/// Provenance comes from a real accepted Unix socket plus checked root/Attach.
/// No Deserialize, wire constructor, or client-controlled uid/pid.
#[derive(Clone)]
pub(crate) struct VerifiedUnixPeer {
    uid: u32,
    instance: Uuid,
    live: Weak<AtomicBool>,
}
impl VerifiedUnixPeer {
    pub(crate) fn uid(&self) -> u32 {
        self.uid
    }
    pub(crate) fn instance_id(&self) -> Uuid {
        self.instance
    }
    pub(crate) fn current(&self) -> bool {
        self.live
            .upgrade()
            .is_some_and(|v| v.load(Ordering::Acquire))
    }
}
/// The real physical owner closes this at admission shutdown and retains it
/// through actual stream/task drain. Dropping a proof does not keep a peer live.
pub(super) struct Lifetime(Arc<AtomicBool>);
impl Lifetime {
    pub(super) fn close(&self) {
        self.0.store(false, Ordering::Release);
    }
}
impl Drop for Lifetime {
    fn drop(&mut self) {
        self.close();
    }
}
pub(super) fn authenticate(
    stream: &UnixStream,
    root: &RootSnapshot,
    instance: Uuid,
    attach_instance: Uuid,
) -> Result<(VerifiedUnixPeer, Lifetime)> {
    let uid = stream.peer_cred().map_err(|_| Error::Unauthorized)?.uid();
    let current = sodashitsu_persist::file::current_uid().map_err(|_| Error::Unsupported)?;
    if uid != root.uid || uid != current || instance.is_nil() || attach_instance != instance {
        return Err(Error::Unauthorized);
    }
    let live = Arc::new(AtomicBool::new(true));
    Ok((
        VerifiedUnixPeer {
            uid,
            instance,
            live: Arc::downgrade(&live),
        },
        Lifetime(live),
    ))
}

#[cfg(test)]
pub(crate) mod fixture;
