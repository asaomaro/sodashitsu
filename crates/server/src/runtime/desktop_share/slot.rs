//! Bind the admitted source to the desktop mux's actual physical writes.
//! The unarmed interval carries only the HTTP upgrade; the handler arms the
//! slot before it can enqueue any source payload.
use super::worker::SourceGate;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Default)]
pub(in crate::runtime) struct WriteSlot {
    gate: Arc<Mutex<Option<SourceGate>>>,
    armed: Arc<AtomicBool>,
}
impl WriteSlot {
    pub(in crate::runtime) fn arm(&self, gate: SourceGate) -> bool {
        let Ok(mut slot) = self.gate.lock() else {
            return false;
        };
        if slot.is_some() {
            return false;
        }
        *slot = Some(gate);
        self.armed.store(true, Ordering::Release);
        true
    }
    // OwnedIo may be polled while authorize holds the slot lock. This read
    // must never acquire that lock or re-enter the actor/source policy gates.
    pub(in crate::runtime) fn armed(&self) -> bool {
        self.armed.load(Ordering::Acquire)
    }
    /// Hold the slot over the poll: arming cannot race a pre-arm write. Once
    /// armed, detach/session/policy/source retirement fences every physical
    /// write and flush, including data previously queued in the mux.
    pub(in crate::runtime) fn authorize<T>(&self, poll: impl FnOnce() -> T) -> Option<T> {
        let slot = self.gate.lock().ok()?;
        match slot.as_ref() {
            Some(gate) => gate.publish(poll),
            None => Some(poll()),
        }
    }
}
