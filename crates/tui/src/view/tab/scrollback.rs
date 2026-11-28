//! Viewer-owned state for a particular transport, pane run and painted frame.
use crate::{
    connection::tab::Stamp,
    input::scrollback::DrawEpoch,
    interactive::Owner,
    screen::BodyGeometry,
    scrollback::{Browse, CellPos, CopyCandidate, SearchJob},
};
use sodashitsu_terminal::render::InputModes;

#[derive(Clone)]
pub(super) struct FrameWitness {
    pub(super) owner: Owner,
    pub(super) stamp: Stamp,
    pub(super) epoch: DrawEpoch,
    pub(super) size: (usize, usize),
    pub(super) geometry: BodyGeometry,
    pub(super) modes: InputModes,
}

pub(super) struct CopyIntent {
    pub(super) owner: Owner,
    pub(super) stamp: Stamp,
    pub(super) epoch: DrawEpoch,
    pub(super) candidate: CopyCandidate,
}

pub(super) struct BrowseSession {
    pub(super) owner: Owner,
    pub(super) browse: Browse,
    pub(super) search: Option<(u64, SearchJob)>,
    pub(super) copy: Option<CopyIntent>,
    pub(super) anchor: Option<CellPos>,
    pub(super) word_drag: bool,
    pub(super) last_click: Option<(CellPos, tokio::time::Instant)>,
    pub(super) gesture_columns: usize,
    pub(super) rail_grab: Option<usize>,
    pub(super) rail_binding: Option<(crate::tab_layout::Area, usize)>,
}

pub(super) enum BrowsePhase {
    Off,
    Open(BrowseSession),
    Returning { owner: Owner, after: DrawEpoch },
}

pub(super) struct ForwardGesture {
    pub(super) owner: Owner,
    pub(super) geometry: BodyGeometry,
    pub(super) modes: InputModes,
    pub(super) button: u8,
    pub(super) sent: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{connection::machine::MachineRealm, navigation::TabScope, scrollback::BufferKind};
    use sodashitsu_protocol::pane_invocation::Target;
    use uuid::Uuid;

    #[test]
    fn owner_distinguishes_realm_socket_scope_run_and_buffer() {
        let owner = Owner {
            realm: None,
            connection_epoch: Uuid::from_u128(1),
            scope: TabScope {
                workspace: Uuid::from_u128(2),
                tab: Uuid::from_u128(3),
            },
            target: Target {
                pane_id: Uuid::from_u128(4),
                run_id: Uuid::from_u128(5),
            },
            buffer: BufferKind::Normal,
        };
        let mut next = owner;
        next.realm = Some(MachineRealm {
            runtime_id: Uuid::from_u128(6),
            machine_id: Uuid::from_u128(7),
            profile_generation: Uuid::from_u128(8),
            peer_instance_id: Uuid::from_u128(9),
            scope_id: Uuid::from_u128(10),
        });
        assert_ne!(owner, next);
        next = owner;
        next.connection_epoch = Uuid::from_u128(11);
        assert_ne!(owner, next);
        next = owner;
        next.scope.tab = Uuid::from_u128(12);
        assert_ne!(owner, next);
        next = owner;
        next.target.run_id = Uuid::from_u128(13);
        assert_ne!(owner, next);
        next = owner;
        next.buffer = BufferKind::Alternate;
        assert_ne!(owner, next);
    }
}
