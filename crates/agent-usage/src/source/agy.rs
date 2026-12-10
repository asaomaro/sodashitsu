//! Resolve one server-selected AGY transcript. No provider identity is inferred
//! from directory ordering or transcript contents.
use super::{Record, Search, record_metadata_with_limit};
use sodashitsu_persist::{Result, operation::Context};
use sodashitsu_protocol::agent_report::{AgySessionId, SessionId};
use std::path::Path;

/// The caller chooses the fixed brain root and authenticated session; the
/// callback retains the opened descriptor and must check `still_named` before
/// publishing. The provider does not supply a session.start header.
pub(super) fn visit<T>(
    context: &Context,
    search: &mut Search,
    root: Option<&Path>,
    session: &SessionId,
    maximum: u64,
    mut use_record: impl FnMut(&mut Search, Record<'_, '_>) -> Result<Option<T>>,
) -> Result<Option<T>> {
    let Some(id) = AgySessionId::parse(session.as_str()) else {
        return Ok(None);
    };
    let Some(root) = root else { return Ok(None) };
    let Some(root) = search.root(context, root)? else {
        return Ok(None);
    };
    let Some(session_dir) = search.child(context, &root, Path::new(id.as_str()))? else {
        return Ok(None);
    };
    let Some(system) = search.child(context, &session_dir, Path::new(".system_generated"))? else {
        return Ok(None);
    };
    let Some(logs) = search.child(context, &system, Path::new("logs"))? else {
        return Ok(None);
    };
    let name = Path::new("transcript.jsonl");
    let Some(metadata) = record_metadata_with_limit(context, search, &logs, name, maximum)? else {
        return Ok(None);
    };
    let limit = usize::try_from(maximum)
        .unwrap_or(usize::MAX)
        .min(usize::MAX - 1);
    let Some(record) = Record::open_with_limit(context, search, &logs, name, metadata, limit)?
    else {
        return Ok(None);
    };
    use_record(search, record)
}
