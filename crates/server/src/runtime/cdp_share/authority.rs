//! Binding to the actual viewer socket, authenticated lease and B actor.
use crate::runtime::{bridge::realm::WeakActor, lifecycle::ConnectionGrant};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
#[derive(Clone)]
pub(in crate::runtime) struct ViewerLife {
    live: Arc<Mutex<bool>>,
    grant: ConnectionGrant,
    actor: Option<WeakActor>,
}
impl ViewerLife {
    pub fn new(grant: ConnectionGrant, actor: Option<WeakActor>) -> Self {
        Self {
            live: Arc::new(Mutex::new(true)),
            grant,
            actor,
        }
    }
    pub fn retire(&self) {
        if let Ok(mut live) = self.live.lock() {
            *live = false
        }
    }
    pub fn publish<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        self.grant
            .publish_with_attachment(self.actor.as_ref(), || {
                let live = self.live.lock().ok()?;
                if !*live {
                    return None;
                }
                Some(f())
            })
            .ok()
            .flatten()
    }
}
/// Unique per share; never retarget this guard to another share or socket.
#[derive(Clone)]
pub(in crate::runtime) struct ShareLife {
    viewer: ViewerLife,
    source: Arc<Mutex<bool>>,
    share: Arc<Mutex<bool>>,
    available: tokio::sync::watch::Receiver<bool>,
}
impl ShareLife {
    pub fn new(
        viewer: ViewerLife,
        source: Arc<Mutex<bool>>,
        available: tokio::sync::watch::Receiver<bool>,
    ) -> Self {
        Self {
            viewer,
            source,
            share: Arc::new(Mutex::new(true)),
            available,
        }
    }
    pub fn retire(&self) {
        if let Ok(mut share) = self.share.lock() {
            *share = false
        }
    }
    pub fn retired(&self) -> bool {
        self.share.lock().map_or(true, |live| !*live)
    }
    pub fn publish<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        self.viewer
            .publish(|| {
                let source = self.source.lock().ok()?;
                if !*source {
                    return None;
                }
                let share = self.share.lock().ok()?;
                if !*share {
                    return None;
                }
                let available = self.available.borrow();
                if !*available {
                    return None;
                }
                Some(f())
            })
            .flatten()
    }
}
// Input authority is independent of frame/share authority. A control-off
// invalidates queued control-on/input/viewport, while viewport changes only
// invalidate old-coordinate input. Both locks are held over each actual poll.
#[derive(Clone, Default)]
pub(in crate::runtime) struct ControlGeneration(Arc<Mutex<(u64, u64)>>);
impl ControlGeneration {
    pub fn release(&self) -> Option<()> {
        let mut g = self.0.lock().ok()?;
        g.0 = g.0.checked_add(1)?;
        Some(())
    }
    pub fn viewport(&self) -> Option<()> {
        let mut g = self.0.lock().ok()?;
        g.1 = g.1.checked_add(1)?;
        Some(())
    }
    pub fn proof(&self, share: ShareLife, coordinates: bool) -> Option<ControlProof> {
        let g = self.0.lock().ok()?;
        Some(ControlProof {
            share,
            generation: self.clone(),
            control: g.0,
            coordinates: coordinates.then_some(g.1),
        })
    }
}
#[derive(Clone)]
pub(in crate::runtime) struct ControlProof {
    share: ShareLife,
    generation: ControlGeneration,
    control: u64,
    coordinates: Option<u64>,
}
impl ControlProof {
    pub fn stale(&self) -> bool {
        self.share.retired()
            || self.generation.0.lock().map_or(true, |g| {
                g.0 != self.control || self.coordinates.is_some_and(|v| v != g.1)
            })
    }
    pub fn publish<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        self.share
            .publish(|| {
                let g = self.generation.0.lock().ok()?;
                if g.0 != self.control || self.coordinates.is_some_and(|v| v != g.1) {
                    return None;
                }
                Some(f())
            })
            .flatten()
    }
}
/// Bind the viewer before status, then at most one immutable share. The
/// physical mux write guard is never retargeted to a second share.
enum Slot {
    Empty,
    Viewer(ViewerLife),
    Share(ShareLife),
}
#[derive(Clone)]
pub(in crate::runtime) struct WriteSlot {
    gate: Arc<Mutex<Slot>>,
    armed: Arc<AtomicBool>,
}
impl Default for WriteSlot {
    fn default() -> Self {
        Self {
            gate: Arc::new(Mutex::new(Slot::Empty)),
            armed: Arc::new(AtomicBool::new(false)),
        }
    }
}
impl WriteSlot {
    pub(in crate::runtime) fn arm_viewer(&self, viewer: ViewerLife) -> bool {
        let Ok(mut slot) = self.gate.lock() else {
            return false;
        };
        if !matches!(*slot, Slot::Empty) {
            return false;
        }
        *slot = Slot::Viewer(viewer);
        self.armed.store(true, Ordering::Release);
        true
    }
    pub(in crate::runtime) fn arm(&self, gate: ShareLife) -> bool {
        let Ok(mut slot) = self.gate.lock() else {
            return false;
        };
        if !matches!(*slot, Slot::Viewer(_)) {
            return false;
        }
        *slot = Slot::Share(gate);
        true
    }
    pub(in crate::runtime) fn armed(&self) -> bool {
        self.armed.load(Ordering::Acquire)
    }
    pub(in crate::runtime) fn authorize<T>(&self, poll: impl FnOnce() -> T) -> Option<T> {
        let slot = self.gate.lock().ok()?;
        match &*slot {
            Slot::Empty => Some(poll()),
            Slot::Viewer(viewer) => viewer.publish(poll),
            Slot::Share(share) => share.publish(poll),
        }
    }
}
