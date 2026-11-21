//! Register a verified archive in the engine history without overwriting files.
use super::archive::project_error;
use crate::runtime::work_binding::{Project, memory::Area};
use sodashitsu_agent_usage::{
    NativePresence, Sources, rewrite_verified_transfer, verify_archived_transfer,
};
use sodashitsu_persist::{
    self as persist, Kind, Stage, TargetEffect,
    atomic::{PreparedStream, StreamPlacement},
    file::{BoundedFile, ParentDir, ReadPolicy},
    operation::Context,
};
use sodashitsu_protocol::agent_transfer::{
    Install, InstallResult, MAX_FOLDER_BYTES, TRANSCRIPT_BYTES,
};
use std::{
    io::{ErrorKind, Write},
    path::Path,
};
use uuid::Uuid;

const TRANSCRIPT: &str = "transcript.jsonl";
const HANDOFF: &str = "SODASHITSU-HANDOFF.md";
const NOTE_BYTES: usize = 16 * 1024;

struct Archive<'op> {
    area: Area<'op>,
    directory: ParentDir<'op>,
    record: BoundedFile<'op>,
    note: BoundedFile<'op>,
    id: Uuid,
}

impl<'op> Archive<'op> {
    fn open(context: &'op Context, project: &Project, install: &Install) -> persist::Result<Self> {
        let project = project.pin(context).map_err(project_error)?;
        let pane = install.target.manifest.source_pane_id;
        let area = Area::open(context, project, pane, false).map_err(project_error)?;
        let id = install.receipt_id;
        let directory = area.open_handoff(context, id).map_err(|error| {
            if error == crate::runtime::Error::NotFound {
                persist::Error::new(Kind::Io(ErrorKind::NotFound), Stage::Read)
            } else {
                project_error(error)
            }
        })?;
        let policy = |maximum| ReadPolicy {
            max_bytes: maximum,
            expected_uid: Some(area.uid()),
            forbidden_mode: 0o177,
        };
        let record = BoundedFile::open_at(
            context,
            &directory,
            Path::new(TRANSCRIPT),
            policy(TRANSCRIPT_BYTES as usize),
        )?;
        let note =
            BoundedFile::open_at(context, &directory, Path::new(HANDOFF), policy(NOTE_BYTES))?;
        if record.metadata().links != 1 || note.metadata().links != 1 {
            return Err(persist::Error::new(Kind::Permissions, Stage::Read));
        }
        let opened = Self {
            area,
            directory,
            record,
            note,
            id,
        };
        opened.verify(context)?;
        Ok(opened)
    }

    fn verify(&self, context: &Context) -> persist::Result<()> {
        self.area
            .verify_handoff(context, &self.directory, self.id)
            .map_err(project_error)?;
        for (name, file) in [(TRANSCRIPT, &self.record), (HANDOFF, &self.note)] {
            if self.directory.entry_metadata(context, Path::new(name))? != file.metadata() {
                return Err(persist::Error::new(Kind::IdentityChanged, Stage::Read));
            }
        }
        Ok(())
    }
}

pub(super) fn install(
    context: &Context,
    project: &Project,
    install: &Install,
    sources: &Sources,
    accept: impl FnOnce(&mut dyn FnMut() -> persist::Result<()>) -> persist::Result<()>,
    on_possible_placement: impl FnOnce(),
    #[cfg(test)] after_first_lookup: impl FnOnce(),
    #[cfg(test)] before_last_check: impl FnOnce(),
    #[cfg(test)] before_sync: impl FnOnce() -> persist::Result<()>,
) -> persist::Result<InstallResult> {
    let receipt = Archive::open(context, project, install)?;
    let manifest = &install.target.manifest;
    verify_archived_transfer(context, &receipt.record, manifest)?;
    let fallback = |result| {
        project.verify(context).map_err(project_error)?;
        receipt.verify(context)?;
        Ok(result)
    };
    let Some(history) = sources.native_history(manifest, project.as_str()) else {
        return fallback(InstallResult::Unavailable);
    };
    match history.presence(context)? {
        NativePresence::Existing => return fallback(InstallResult::Existing),
        NativePresence::Unavailable => return fallback(InstallResult::Unavailable),
        NativePresence::Absent => {}
    }
    #[cfg(test)]
    after_first_lookup();
    let target = match history.target(context) {
        Ok(target) => target,
        Err(error) if matches!(error.kind, Kind::Cancelled | Kind::TimedOut) => return Err(error),
        Err(_) => return fallback(InstallResult::Unavailable),
    };
    let staged = PreparedStream::prepare(context, target.parent(), target.name(), |file| {
        rewrite_verified_transfer(context, &receipt.record, manifest, project.as_str(), file)
    });
    let staged = match staged {
        Err(error)
            if error.stage == Stage::Prepare
                && matches!(
                    error.kind,
                    Kind::Unsupported
                        | Kind::Permissions
                        | Kind::Io(ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem)
                ) =>
        {
            return fallback(InstallResult::Unavailable);
        }
        result => result?,
    };
    match history.presence(context)? {
        NativePresence::Existing => return fallback(InstallResult::Existing),
        NativePresence::Unavailable => return fallback(InstallResult::Unavailable),
        NativePresence::Absent => {}
    }
    project.verify(context).map_err(project_error)?;
    receipt.verify(context)?;
    target.verify(context)?;
    let path = target.parent().path().join(target.name());
    let Some(path) = path.to_str() else {
        return fallback(InstallResult::Unavailable);
    };
    if path.len() > MAX_FOLDER_BYTES || path.chars().any(char::is_control) {
        return fallback(InstallResult::Unavailable);
    }
    let outcome = staged.publish(context, accept, || {
        #[cfg(test)]
        before_last_check();
        project.verify(context).map_err(project_error)?;
        receipt.verify(context)?;
        target.verify(context)
    });
    if context.target_effect() != TargetEffect::None {
        on_possible_placement();
    }
    match outcome? {
        StreamPlacement::Existing => return fallback(InstallResult::Existing),
        StreamPlacement::Unsupported => return fallback(InstallResult::Unavailable),
        StreamPlacement::Placed { cleanup_incomplete } => {
            if cleanup_incomplete {
                let _ = writeln!(
                    std::io::stderr().lock(),
                    "could not remove private session history staging directory"
                );
            }
        }
    }
    #[cfg(test)]
    before_sync()?;
    target.sync(context)?;
    Ok(InstallResult::Installed {
        native_path: path.to_owned(),
    })
}

#[cfg(all(test, target_env = "gnu"))]
mod tests;
