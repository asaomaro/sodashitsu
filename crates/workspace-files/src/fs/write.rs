use super::*;
use sodashitsu_persist::{
    Kind, Stage,
    atomic::{CommitMode, PreparedWrite},
};
use std::cell::Cell;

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
fn check_read(context: &Context, ticket: &ReadTicket) -> Result<()> {
    let actual = read(context, &ticket.project, &ticket.path)?;
    if actual.ticket.metadata != ticket.metadata
        || actual.ticket.version != ticket.version
        || !actual.ticket.writable
    {
        return Err(Error::Changed);
    }
    Ok(())
}
fn save_inner(
    context: &Context,
    ticket: &ReadTicket,
    text: &Text,
    current: impl FnOnce() -> Result<()>,
    before_commit: impl FnOnce(),
) -> Result<Version> {
    if !ticket.writable {
        return Err(Error::Unsupported);
    }
    check_read(context, ticket)?;
    let mut parts: Vec<_> = ticket.path.as_str().split('/').collect();
    let name = parts.pop().ok_or(Error::Invalid)?;
    let parents = parents(context, &ticket.project, &parts)?;
    let parent = parents.last().expect("root");
    let version = Version::of(text.as_str().as_bytes());
    let prepared = PreparedWrite::prepare_with_mode(
        context,
        parent,
        Path::new(name),
        text.as_str().as_bytes(),
        ticket.metadata.mode,
    )
    .map_err(persistence)?;
    before_commit();
    let rejected = Cell::new(None);
    let result = prepared.commit_with_check(context, None, CommitMode::Replace, || {
        let checked = (|| {
            verify(context, &parents)?;
            check_read(context, ticket)?;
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
