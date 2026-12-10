//! Resolve a single verified current Grok or Cursor transcript across groups.
use super::{Record, Search, record_metadata_with_limit};
use sodashitsu_persist::{Error, Kind, Result, Stage, operation::Context};
use sodashitsu_protocol::agent_report::{ReportedEngine, SessionId};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub(super) enum Leaf {
    Conversation,
    GrokUsage,
    Updates,
}

pub(super) fn visit<T>(
    context: &Context,
    search: &mut Search,
    root: Option<&Path>,
    engine: ReportedEngine,
    session: &SessionId,
    maximum: u64,
    use_record: impl FnMut(&mut Search, Record<'_, '_>) -> Result<Option<T>>,
) -> Result<Option<T>> {
    visit_leaf(
        context,
        search,
        root,
        engine,
        session,
        maximum,
        Leaf::Conversation,
        use_record,
    )
}

pub(super) fn visit_leaf<T>(
    context: &Context,
    search: &mut Search,
    root: Option<&Path>,
    engine: ReportedEngine,
    session: &SessionId,
    maximum: u64,
    leaf: Leaf,
    mut use_record: impl FnMut(&mut Search, Record<'_, '_>) -> Result<Option<T>>,
) -> Result<Option<T>> {
    if matches!(leaf, Leaf::GrokUsage | Leaf::Updates) && engine != ReportedEngine::Grok {
        return Ok(None);
    }
    if !matches!(engine, ReportedEngine::Grok | ReportedEngine::Cursor)
        || engine.parse_session(session.as_str()).is_none()
    {
        return Ok(None);
    }
    let Some(root) = root else { return Ok(None) };
    let cutoff = Instant::now() + Duration::from_secs(1);
    search.cutoff = Some(search.cutoff.map_or(cutoff, |old| old.min(cutoff)));
    let Some(root) = search.root(context, root)? else {
        return Ok(None);
    };
    let groups = search.names(context, &root)?;
    let mut candidates = Vec::new();
    let mut grok_directories = 0;
    for (index, group) in groups.iter().enumerate() {
        if index >= 1000 || !search.within_cutoff() {
            search.partial = true;
            break;
        }
        let Some(meta) = search.available(root.entry_metadata(context, Path::new(group)))? else {
            continue;
        };
        match meta.file_type {
            sodashitsu_persist::file::FileType::Regular
            | sodashitsu_persist::file::FileType::Other => continue,
            sodashitsu_persist::file::FileType::Symlink => {
                search.partial = true;
                continue;
            }
            sodashitsu_persist::file::FileType::Directory => {}
        }
        let Some(dir) = search.child(context, &root, Path::new(group))? else {
            continue;
        };
        let base = if engine == ReportedEngine::Cursor {
            let Some(dir) = search.child(context, &dir, Path::new("agent-transcripts"))? else {
                continue;
            };
            dir
        } else {
            dir
        };
        let Some(dir) = search.child(context, &base, Path::new(session.as_str()))? else {
            continue;
        };
        if engine == ReportedEngine::Grok {
            grok_directories += 1;
            if grok_directories > 1 {
                search.partial = true;
                return Ok(None);
            }
        }
        let filename = if matches!(leaf, Leaf::GrokUsage) {
            PathBuf::from("usage.json")
        } else if matches!(leaf, Leaf::Updates) {
            PathBuf::from("updates.jsonl")
        } else if engine == ReportedEngine::Grok {
            PathBuf::from("chat_history.jsonl")
        } else {
            PathBuf::from(format!("{}.jsonl", session.as_str()))
        };
        if let Some(metadata) =
            record_metadata_with_limit(context, search, &dir, &filename, maximum)?
        {
            dir.verify_current(context)?;
            candidates.push((dir.path().to_owned(), dir.identity(), filename, metadata));
            if candidates.len() > 1 {
                search.partial = true;
                return Ok(None);
            }
        }
    }
    if search.partial || search.changed || candidates.len() != 1 {
        return Ok(None);
    }
    let (path, identity, name, metadata) = candidates.pop().expect("one candidate");
    let Some(dir) = search.root(context, &path)? else {
        return Ok(None);
    };
    if dir.identity() != identity {
        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
    }
    let limit = usize::try_from(maximum)
        .unwrap_or(usize::MAX)
        .min(usize::MAX - 1);
    let Some(record) = Record::open_with_limit(context, search, &dir, &name, metadata, limit)?
    else {
        return Ok(None);
    };
    use_record(search, record)
}
