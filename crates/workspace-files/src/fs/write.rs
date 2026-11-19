use super::*;
use sodashitsu_persist::{
    Kind, Stage,
    atomic::{CommitMode, PreparedWrite},
};
use std::cell::Cell;

struct SaveHooks<Prepared, Checked> {
    after_prepare: Prepared,
    after_final_read: Checked,
}

impl<Prepared: FnOnce()> SaveHooks<Prepared, fn()> {
    fn after_prepare(after_prepare: Prepared) -> Self {
        Self {
            after_prepare,
            after_final_read: || {},
        }
    }
}

/// Validate the previously read file and replace it once.
/// The predicate must perform only the caller's finite current-authority check.
/// Real target effect and cleanup are observed through the owning Context monitor,
/// including when this function returns an error after replacement.
pub fn save(
    context: &Context,
    ticket: &ReadTicket,
    text: &Text,
    current: impl FnOnce() -> Result<()>,
) -> Result<Version> {
    save_inner(context, ticket, text, current, || {})
}

/// Replace the file only within the physical project that issued the ticket.
pub fn save_scoped(
    context: &Context,
    ticket: &ScopedReadTicket,
    text: &Text,
    current: impl FnOnce() -> Result<()>,
) -> Result<Version> {
    save_scoped_inner(
        context,
        ticket,
        text,
        current,
        SaveHooks::after_prepare(|| {}),
    )
}

fn check_read(
    context: &Context,
    parents: &[ParentDir<'_>],
    name: &Path,
    ticket: &ReadTicket,
) -> Result<()> {
    verify(context, parents)?;
    let parent = parents.last().expect("root");
    let (metadata, bytes) = read_stable_at(context, parent, name, limits::TEXT_BYTES)?;
    let text = Text::try_from(String::from_utf8(bytes).map_err(|_| Error::Invalid)?)?;
    verify(context, parents)?;
    if parent.entry_metadata(context, name).map_err(persistence)? != metadata
        || metadata != ticket.metadata
        || Version::of(text.as_str().as_bytes()) != ticket.version
        || !writable(metadata)?
    {
        return Err(Error::Changed);
    }
    Ok(())
}

fn write_location(ticket: &ReadTicket) -> Result<(Vec<&str>, &Path)> {
    if !ticket.writable {
        return Err(Error::Unsupported);
    }
    let mut parts: Vec<_> = ticket.path.as_str().split('/').collect();
    let name = Path::new(parts.pop().ok_or(Error::Invalid)?);
    Ok((parts, name))
}

fn save_inner(
    context: &Context,
    ticket: &ReadTicket,
    text: &Text,
    current: impl FnOnce() -> Result<()>,
    before_commit: impl FnOnce(),
) -> Result<Version> {
    let (parts, name) = write_location(ticket)?;
    let parents = parents(context, &ticket.project, &parts)?;
    save_pinned(
        context,
        ticket,
        text,
        current,
        SaveHooks::after_prepare(before_commit),
        &parents,
        name,
    )
}

fn save_scoped_inner(
    context: &Context,
    scoped: &ScopedReadTicket,
    text: &Text,
    current: impl FnOnce() -> Result<()>,
    hooks: SaveHooks<impl FnOnce(), impl FnOnce()>,
) -> Result<Version> {
    let ticket = &scoped.file;
    let (parts, name) = write_location(ticket)?;
    let pinned = open_project(context, &ticket.project.root).map_err(scoped_root_error)?;
    with_scoped_root(context, pinned, &scoped.instance, |context, pinned| {
        if managed_edit_path(pinned.path()) {
            return Err(Error::Unsupported);
        }
        let invalidated = AtomicBool::new(false);
        let parents = child_directories(context, pinned, &parts, Some(&invalidated))?;
        let result = save_pinned(context, ticket, text, current, hooks, &parents, name);
        if invalidated.load(Ordering::Relaxed) {
            parents[0].verify_current(context).map_err(persistence)?;
            return Err(Error::Changed);
        }
        result
    })
}

fn save_pinned(
    context: &Context,
    ticket: &ReadTicket,
    text: &Text,
    current: impl FnOnce() -> Result<()>,
    hooks: SaveHooks<impl FnOnce(), impl FnOnce()>,
    parents: &[ParentDir<'_>],
    name: &Path,
) -> Result<Version> {
    check_read(context, parents, name, ticket)?;
    let parent = parents.last().expect("root");
    let version = Version::of(text.as_str().as_bytes());
    let prepared = PreparedWrite::prepare_with_mode(
        context,
        parent,
        name,
        text.as_str().as_bytes(),
        ticket.metadata.mode,
    )
    .map_err(persistence)?;
    (hooks.after_prepare)();
    let rejected = Cell::new(None);
    let result = prepared.commit_with_check(context, None, CommitMode::Replace, || {
        let checked = (|| {
            check_read(context, parents, name, ticket)?;
            (hooks.after_final_read)();
            if Instant::now() >= context.deadline() {
                return Err(Error::TimedOut);
            }
            current()
        })();
        match checked {
            Ok(()) => Ok(()),
            Err(reason) => {
                rejected.set(Some(reason));
                Err(sodashitsu_persist::Error::new(
                    Kind::ConditionChanged,
                    Stage::Commit,
                ))
            }
        }
    });
    match result {
        Ok(_) => Ok(version),
        Err(error) => Err(rejected.get().unwrap_or_else(|| persistence(error))),
    }
}
#[cfg(all(test, target_os = "linux"))]
mod tests;
