//! Fixed Muse session locator. No latest-file fallback.
use super::{Record, Search, codex, record_metadata_with_limit};
use sodashitsu_persist::{Result, operation::Context};
use sodashitsu_protocol::agent_report::{MuseSessionId, SessionId};
use std::path::Path;

pub(super) fn visit<T>(
    context: &Context,
    search: &mut Search,
    root: Option<&Path>,
    session: &SessionId,
    maximum: u64,
    mut use_record: impl FnMut(&mut Search, Record<'_, '_>) -> Result<Option<T>>,
) -> Result<Option<T>> {
    if MuseSessionId::parse(session.as_str()).is_none() {
        return Ok(None);
    }
    let mut candidates = Vec::new();
    codex::days(context, search, root, |search, day, names| {
        if !names
            .iter()
            .any(|name| name.as_os_str() == std::ffi::OsStr::new(session.as_str()))
        {
            return Ok(None::<()>);
        }
        let Some(dir) = search.child(context, day, Path::new(session.as_str()))? else {
            return Ok(None);
        };
        let name = Path::new("session.jsonl");
        if let Some(metadata) = record_metadata_with_limit(context, search, &dir, name, maximum)? {
            dir.verify_current(context)?;
            candidates.push((dir.path().to_owned(), dir.identity(), metadata));
            if candidates.len() > 1 {
                search.partial = true;
                return Ok(Some(()));
            }
        }
        Ok(None)
    })?;
    // A bounded partial traversal cannot rule out a duplicate UUID elsewhere.
    if search.partial || search.changed || candidates.len() != 1 {
        return Ok(None);
    }
    let (path, identity, metadata) = candidates.pop().expect("one candidate");
    let Some(dir) = search.root(context, &path)? else {
        return Ok(None);
    };
    if dir.identity() != identity {
        return Err(sodashitsu_persist::Error::new(
            sodashitsu_persist::Kind::IdentityChanged,
            sodashitsu_persist::Stage::Read,
        ));
    }
    let limit = usize::try_from(maximum)
        .unwrap_or(usize::MAX)
        .min(usize::MAX - 1);
    let Some(record) = Record::open_with_limit(
        context,
        search,
        &dir,
        Path::new("session.jsonl"),
        metadata,
        limit,
    )?
    else {
        return Ok(None);
    };
    use_record(search, record)
}
