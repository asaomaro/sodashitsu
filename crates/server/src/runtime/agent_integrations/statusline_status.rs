//! Read-only projection for agent_integrations_status.
use super::{statusline_state as state, statusline_workflow::private_side};
use sodashitsu_persist::{
    Kind,
    file::{BoundedFile, ParentDir, ReadPolicy},
    operation::Context,
};
use sodashitsu_protocol::statusline_wrap::{self, State};
use std::path::Path;

fn invalid() -> State {
    State::Invalid
}
pub fn read(ctx: &Context, settings: &Path, sidecar: &Path) -> State {
    let policy = match ReadPolicy::private(256 * 1024) {
        Ok(p) => p,
        Err(_) => return invalid(),
    };
    let settings_bytes = match BoundedFile::open(ctx, settings, policy) {
        Ok(file) => match file.read_stable(ctx) {
            Ok(bytes) => Some(bytes),
            Err(_) => return invalid(),
        },
        Err(e) if e.kind == Kind::Io(std::io::ErrorKind::NotFound) => None,
        Err(_) => return invalid(),
    };
    let (Some(parent), Some(name)) = (sidecar.parent(), sidecar.file_name()) else {
        return invalid();
    };
    let side_bytes = match ParentDir::open(ctx, parent) {
        Ok(parent) => match private_side(ctx, &parent, Path::new(name)) {
            Ok(snapshot) => snapshot.bytes,
            Err(_) => return invalid(),
        },
        Err(e) if e.kind == Kind::Io(std::io::ErrorKind::NotFound) => None,
        Err(_) => return invalid(),
    };
    let parsed = match side_bytes.as_deref() {
        None => None,
        Some(bytes) => match statusline_wrap::decode_sidecar(bytes) {
            Ok(value) => Some(value),
            Err(_) => return invalid(),
        },
    };
    match state::classify(settings_bytes.as_deref(), parsed.as_ref(), sidecar).state {
        state::State::None | state::State::Recoverable => State::None,
        state::State::Installed => State::Installed,
        state::State::Detached => State::Detached,
        state::State::Invalid => State::Invalid,
    }
}
