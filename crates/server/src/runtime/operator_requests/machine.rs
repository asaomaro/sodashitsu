use crate::runtime::storage::StateFiles;
use sodashitsu_persist::{
    Kind,
    file::{Identity, ParentDir},
    operation::Context,
};
use sodashitsu_protocol::agent_report::Engine;
use sodashitsu_tasks::{
    Cancellation, Id, InitialLaunch, machine_operator::Instruction, operator::LaunchFailure,
};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, LaunchFailure>;

/// A persistent A-local work directory scoped to one B boot and workspace.
pub(super) struct WorkingDirectory {
    peer: Id,
    workspace: Id,
    path: PathBuf,
    identity: Identity,
}

fn directory<'a>(
    files: &StateFiles,
    context: &'a Context,
    peer: Id,
    workspace: Id,
    create: bool,
) -> Result<ParentDir<'a>> {
    let mut parent = files
        .checked_parent(context)
        .map_err(|_| LaunchFailure::ProjectChanged)?;
    for name in [
        "machine-work".to_owned(),
        peer.as_uuid().to_string(),
        workspace.as_uuid().to_string(),
    ] {
        let path = Path::new(&name);
        let child = if create {
            ParentDir::create_child_private(context, &parent, path).map(|(child, _)| child)
        } else {
            ParentDir::open_child(context, &parent, path)
        };
        parent = child.map_err(directory_failure)?;
        // The shared state policy prevents group or other writes. The
        // operator's work tree also keeps its contents private to this uid.
        if parent.metadata(context).map_err(directory_failure)?.mode & 0o077 != 0 {
            return Err(LaunchFailure::ProjectChanged);
        }
    }
    parent.verify_current(context).map_err(directory_failure)?;
    Ok(parent)
}

impl WorkingDirectory {
    pub(super) fn prepare(
        files: &StateFiles,
        context: &Context,
        peer: Id,
        workspace: Id,
    ) -> Result<Self> {
        let owned = directory(files, context, peer, workspace, true)?;
        Ok(Self {
            peer,
            workspace,
            path: owned.path().to_owned(),
            identity: owned.identity(),
        })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn check(&self, files: &StateFiles, context: &Context) -> Result<()> {
        let current = directory(files, context, self.peer, self.workspace, false)?;
        if current.path() != self.path || current.identity() != self.identity {
            return Err(LaunchFailure::ProjectChanged);
        }
        Ok(())
    }

    pub(super) fn launch(
        &self,
        engine: Engine,
        instruction: &Instruction,
        search: &OsStr,
        cancel: &Cancellation,
    ) -> Result<InitialLaunch> {
        let initial =
            InitialLaunch::machine_instruction(self.path(), engine, instruction, search, cancel)
                .map_err(super::launch::preparation_failure)?;
        if !initial.matches_directory(self.identity.device, self.identity.inode) {
            return Err(LaunchFailure::ProjectChanged);
        }
        Ok(initial)
    }
}

fn directory_failure(error: sodashitsu_persist::Error) -> LaunchFailure {
    match error.kind {
        Kind::Cancelled | Kind::TimedOut | Kind::InvalidTimeout => LaunchFailure::Cancelled,
        _ => LaunchFailure::ProjectChanged,
    }
}

#[cfg(test)]
mod tests;
