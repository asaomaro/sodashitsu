use super::super::{Error, Result};
#[cfg(target_os = "linux")]
use super::endpoint::RootSnapshot;
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, Ordering},
};
#[cfg(target_os = "linux")]
use tokio::net::UnixStream;
use tokio::sync::watch;
use uuid::Uuid;
/// Provenance comes from a real accepted Unix socket plus checked root/Attach.
/// No Deserialize, wire constructor, or client-controlled uid/pid.
#[derive(Clone)]
pub(crate) struct VerifiedUnixPeer {
    uid: u32,
    instance: Uuid,
    live: Weak<PeerState>,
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
            .is_some_and(|peer| peer.open.load(Ordering::Acquire))
    }

    pub(super) fn same_connection(&self, other: &Self) -> bool {
        self.live.ptr_eq(&other.live)
    }

    pub(in crate::runtime) async fn ended(&self) {
        if let Some(mut closed) = self.live.upgrade().map(|peer| peer.closed.subscribe()) {
            let _ = closed.wait_for(|closed| *closed).await;
        }
    }

    pub(in crate::runtime) fn with_current<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        let peer = self.live.upgrade()?;
        let _gate = peer.gate.lock().ok()?;
        peer.open.load(Ordering::Acquire).then(effect)
    }
}
struct PeerState {
    // Auth observes this bit while holding its own lock. Only close and
    // effects that need an ordered commit acquire the peer gate.
    open: AtomicBool,
    gate: Mutex<()>,
    closed: watch::Sender<bool>,
}
/// The real physical owner closes this at admission shutdown and retains it
/// through actual stream/task drain. Dropping a proof does not keep a peer live.
pub(super) struct Lifetime(Arc<PeerState>);
impl Lifetime {
    pub(super) fn close(&self) {
        let _gate = self
            .0
            .gate
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.mark_closed();
    }

    fn mark_closed(&self) {
        if self.0.open.swap(false, Ordering::AcqRel) {
            self.0.closed.send_replace(true);
        }
    }

    #[cfg(test)]
    pub(super) fn try_close_for_test(&self) -> bool {
        self.0.gate.try_lock().is_ok_and(|_gate| {
            self.mark_closed();
            true
        })
    }
}
impl Drop for Lifetime {
    fn drop(&mut self) {
        self.close();
    }
}
#[cfg(target_os = "linux")]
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
    let live = Arc::new(PeerState {
        open: AtomicBool::new(true),
        gate: Mutex::new(()),
        closed: watch::channel(false).0,
    });
    Ok((
        VerifiedUnixPeer {
            uid,
            instance,
            live: Arc::downgrade(&live),
        },
        Lifetime(live),
    ))
}

#[cfg(target_os = "linux")]
pub(super) fn authenticate_in_process(
    root: &RootSnapshot,
    instance: Uuid,
) -> Result<(VerifiedUnixPeer, Lifetime)> {
    let current = sodashitsu_persist::file::current_uid().map_err(|_| Error::Unsupported)?;
    if current != root.uid || instance.is_nil() {
        return Err(Error::Unauthorized);
    }
    let live = Arc::new(PeerState {
        open: AtomicBool::new(true),
        gate: Mutex::new(()),
        closed: watch::channel(false).0,
    });
    Ok((
        VerifiedUnixPeer {
            uid: current,
            instance,
            live: Arc::downgrade(&live),
        },
        Lifetime(live),
    ))
}

#[cfg(not(target_os = "linux"))]
pub(super) fn authenticate_in_process_non_linux(
    instance: Uuid,
) -> Result<(VerifiedUnixPeer, Lifetime)> {
    if instance.is_nil() {
        return Err(Error::Unauthorized);
    }
    let live = Arc::new(PeerState {
        open: AtomicBool::new(true),
        gate: Mutex::new(()),
        closed: watch::channel(false).0,
    });
    Ok((
        VerifiedUnixPeer {
            uid: 0,
            instance,
            live: Arc::downgrade(&live),
        },
        Lifetime(live),
    ))
}

#[cfg(all(test, target_os = "linux"))]
pub(crate) mod fixture;
