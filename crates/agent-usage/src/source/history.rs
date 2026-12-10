//! Discover history using the same verified directories and files as live reads.
use super::{
    Metadata, ParentDir, Record, Search, Sources, agy, claude, codex, copilot, grok_cursor, muse,
    record_metadata,
};
use crate::{codex_session_matches, history};
use sodashitsu_persist::{Error, Kind, Result, Stage, file::Identity, operation::Context};
use sodashitsu_protocol::{
    agent_history::{Catalogue, ResumeSessionId, Session},
    agent_report::{Engine, ReportedEngine},
};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const CANDIDATES_PER_ENGINE: usize = 1000;
const HEADERS: usize = 300;
const SCAN_TIME: Duration = Duration::from_secs(3);

fn history_search() -> Search {
    Search {
        cutoff: Some(Instant::now() + SCAN_TIME),
        ..Search::default()
    }
}

struct Candidate {
    parent: PathBuf,
    directory: Identity,
    name: OsString,
    metadata: Metadata,
    engine: ReportedEngine,
    id: ResumeSessionId,
}

/// Evidence for the selected file, compared again before a resume is admitted.
#[derive(Clone, PartialEq, Eq)]
pub struct ResumeRecord {
    parent: PathBuf,
    directory: Identity,
    name: OsString,
    metadata: Metadata,
}

impl ResumeRecord {
    /// The selected record must still occupy its conventional name when the
    /// blocking PTY worker is about to start the engine.
    pub fn verify_current(&self) -> Result<()> {
        sodashitsu_persist::file::verify_exact_entry(
            &self.parent,
            self.directory,
            Path::new(&self.name),
            self.metadata,
        )
    }
}

impl Sources {
    #[cfg(feature = "test-support")]
    pub fn after_catalogue_open_for_test(&self, action: impl FnOnce(&Context) + Send + 'static) {
        *self.after_catalogue_open.lock().unwrap() = Some(Box::new(action));
    }

    pub fn catalogue(&self, context: &Context) -> Result<Catalogue> {
        context.ensure_live()?;
        let mut search = history_search();
        #[cfg(feature = "test-support")]
        {
            search.after_catalogue_open = self.after_catalogue_open.lock().unwrap().take();
        }
        let mut candidates = self.history_candidates(context, &mut search)?;
        // The soft enumeration cutoff still leaves the parent operation's
        // remaining time to read the latest available headers.
        search.cutoff = None;
        candidates.sort_unstable_by(Candidate::recent_first);
        search.partial |= candidates.len() > HEADERS;
        let mut listed = BTreeSet::new();
        let mut sessions = Vec::new();
        for file in candidates.into_iter().take(HEADERS) {
            context.ensure_live()?;
            let key = (file.engine.as_str(), file.id.as_str().to_owned());
            if !listed.contains(&key)
                && let Some(session) = file.row(context, &mut search)?
            {
                listed.insert(key);
                sessions.push(session);
            }
        }
        context.ensure_live()?;
        Ok(Catalogue {
            sessions,
            partial: search.partial,
        })
    }

    fn history_candidates(&self, context: &Context, search: &mut Search) -> Result<Vec<Candidate>> {
        let mut candidates = self.candidates_for(context, search, Engine::Claude)?;
        candidates.extend(self.candidates_for(context, search, Engine::Codex)?);
        // Separate directory/name accounting preserves Copilot coverage when core
        // providers exhaust their enumeration budgets; the same deadline applies.
        let mut copilot_search = Search {
            cutoff: search.cutoff,
            ..Search::default()
        };
        candidates.extend(self.copilot_candidates(context, &mut copilot_search)?);
        search.partial |= copilot_search.partial;
        search.changed |= copilot_search.changed;
        let mut agy_search = Search {
            cutoff: search.cutoff,
            ..Search::default()
        };
        candidates.extend(self.agy_candidates(context, &mut agy_search)?);
        search.partial |= agy_search.partial;
        search.changed |= agy_search.changed;
        let mut muse_search = Search {
            cutoff: search.cutoff,
            ..Search::default()
        };
        candidates.extend(self.muse_candidates(context, &mut muse_search)?);
        search.partial |= muse_search.partial;
        search.changed |= muse_search.changed;
        for engine in [ReportedEngine::Grok, ReportedEngine::Cursor] {
            let mut provider = Search {
                cutoff: search.cutoff,
                ..Search::default()
            };
            let (rows, duplicates) = self.grok_cursor_candidates(context, &mut provider, engine)?;
            if !provider.partial && !provider.changed {
                candidates.extend(rows);
            }
            search.partial |= provider.partial || duplicates;
            search.changed |= provider.changed;
        }
        Ok(candidates)
    }

    fn candidates_for(
        &self,
        context: &Context,
        search: &mut Search,
        engine: Engine,
    ) -> Result<Vec<Candidate>> {
        let mut candidates = Vec::new();
        match engine {
            Engine::Claude => {
                claude::projects(context, search, &self.claude, |search, project| {
                    let names = search.names(context, &project)?;
                    collect(context, search, &project, &names, engine, &mut candidates)
                })?;
            }
            Engine::Codex => {
                codex::days(
                    context,
                    search,
                    self.codex.as_deref(),
                    |search, day, names| {
                        collect(context, search, day, names, engine, &mut candidates)
                            .map(|stop| stop.then_some(()))
                    },
                )?;
            }
        }
        Ok(candidates)
    }

    fn grok_cursor_candidates(
        &self,
        context: &Context,
        search: &mut Search,
        engine: ReportedEngine,
    ) -> Result<(Vec<Candidate>, bool)> {
        let root = if engine == ReportedEngine::Grok {
            self.grok.as_deref()
        } else {
            self.cursor.as_deref()
        };
        let Some(root) = root else {
            return Ok((Vec::new(), false));
        };
        let Some(root) = search.root(context, root)? else {
            return Ok((Vec::new(), false));
        };
        let mut candidates = Vec::new();
        let mut counts = std::collections::BTreeMap::new();
        let groups = search.names(context, &root)?;
        for (index, group) in groups.iter().enumerate() {
            if index >= 1000 || !search.within_cutoff() {
                search.partial = true;
                break;
            }
            let Some(metadata) =
                search.available(root.entry_metadata(context, Path::new(group)))?
            else {
                continue;
            };
            match metadata.file_type {
                super::FileType::Regular | super::FileType::Other => continue,
                super::FileType::Symlink => {
                    search.partial = true;
                    continue;
                }
                super::FileType::Directory => {}
            }
            let Some(group) = search.child(context, &root, Path::new(group))? else {
                continue;
            };
            let base = if engine == ReportedEngine::Cursor {
                let Some(dir) = search.child(context, &group, Path::new("agent-transcripts"))?
                else {
                    continue;
                };
                dir
            } else {
                group
            };
            for name in search.names(context, &base)? {
                let Some(text) = name.to_str() else {
                    search.partial = true;
                    continue;
                };
                let Some(id) = engine
                    .parse_session(text)
                    .and_then(|_| ResumeSessionId::parse(text))
                else {
                    continue;
                };
                if candidates.len() == CANDIDATES_PER_ENGINE {
                    search.partial = true;
                    break;
                }
                let Some(parent) = search.child(context, &base, Path::new(&name))? else {
                    continue;
                };
                if engine == ReportedEngine::Grok {
                    *counts.entry(id.as_str().to_owned()).or_insert(0usize) += 1;
                }
                let filename = if engine == ReportedEngine::Grok {
                    OsString::from("chat_history.jsonl")
                } else {
                    OsString::from(format!("{text}.jsonl"))
                };
                let Some(metadata) =
                    record_metadata(context, search, &parent, Path::new(&filename))?
                else {
                    continue;
                };
                parent.verify_current(context)?;
                if engine == ReportedEngine::Cursor {
                    *counts.entry(id.as_str().to_owned()).or_insert(0usize) += 1;
                }
                candidates.push(Candidate {
                    parent: parent.path().to_owned(),
                    directory: parent.identity(),
                    name: filename,
                    metadata,
                    engine,
                    id,
                });
            }
        }
        let duplicates = counts.values().any(|count| *count > 1);
        candidates.retain(|candidate| counts[candidate.id.as_str()] == 1);
        Ok((candidates, duplicates))
    }

    fn copilot_candidates(&self, context: &Context, search: &mut Search) -> Result<Vec<Candidate>> {
        let mut candidates = Vec::new();
        let Some(root_path) = self.copilot.as_deref() else {
            return Ok(candidates);
        };
        let Some(root) = search.root(context, root_path)? else {
            return Ok(candidates);
        };
        let names = search.names(context, &root)?;
        for name in names.iter().rev() {
            if !search.within_cutoff() {
                break;
            }
            let Some(id) = name.to_str().and_then(|v| {
                ReportedEngine::Copilot.parse_session(v)?;
                ResumeSessionId::parse(v)
            }) else {
                continue;
            };
            if candidates.len() == 300 {
                search.partial = true;
                break;
            }
            let Some(parent) = search.child(context, &root, Path::new(name))? else {
                continue;
            };
            let file = Path::new("events.jsonl");
            let Some(metadata) = record_metadata(context, search, &parent, file)? else {
                continue;
            };
            candidates.push(Candidate {
                parent: parent.path().to_owned(),
                directory: parent.identity(),
                name: file.as_os_str().to_owned(),
                metadata,
                engine: ReportedEngine::Copilot,
                id,
            });
        }
        Ok(candidates)
    }

    fn agy_candidates(&self, context: &Context, search: &mut Search) -> Result<Vec<Candidate>> {
        let mut candidates = Vec::new();
        let Some(root_path) = self.agy.as_deref() else {
            return Ok(candidates);
        };
        let Some(root) = search.root(context, root_path)? else {
            return Ok(candidates);
        };
        let names = search.names(context, &root)?;
        for name in names.iter().rev() {
            if !search.within_cutoff() {
                break;
            }
            let Some(id) = name.to_str().and_then(|v| {
                ReportedEngine::Agy.parse_session(v)?;
                ResumeSessionId::parse(v)
            }) else {
                continue;
            };
            if candidates.len() == 300 {
                search.partial = true;
                break;
            }
            let Some(session) = search.child(context, &root, Path::new(name))? else {
                continue;
            };
            let Some(system) = search.child(context, &session, Path::new(".system_generated"))?
            else {
                continue;
            };
            let Some(parent) = search.child(context, &system, Path::new("logs"))? else {
                continue;
            };
            let file = Path::new("transcript.jsonl");
            let Some(metadata) = record_metadata(context, search, &parent, file)? else {
                continue;
            };
            candidates.push(Candidate {
                parent: parent.path().to_owned(),
                directory: parent.identity(),
                name: file.as_os_str().to_owned(),
                metadata,
                engine: ReportedEngine::Agy,
                id,
            });
        }
        Ok(candidates)
    }

    fn muse_candidates(&self, context: &Context, search: &mut Search) -> Result<Vec<Candidate>> {
        let mut candidates = Vec::new();
        codex::days(
            context,
            search,
            self.muse.as_deref(),
            |search, day, names| {
                for name in names.iter().rev() {
                    if !search.within_cutoff() {
                        break;
                    }
                    let Some(id) = name.to_str().and_then(|v| {
                        ReportedEngine::Muse.parse_session(v)?;
                        ResumeSessionId::parse(v)
                    }) else {
                        continue;
                    };
                    if candidates.len() >= 300 {
                        search.partial = true;
                        return Ok(Some(()));
                    }
                    let Some(dir) = search.child(context, day, Path::new(name))? else {
                        continue;
                    };
                    let file = Path::new("session.jsonl");
                    let Some(metadata) = record_metadata(context, search, &dir, file)? else {
                        continue;
                    };
                    candidates.push(Candidate {
                        parent: dir.path().to_owned(),
                        directory: dir.identity(),
                        name: file.as_os_str().to_owned(),
                        metadata,
                        engine: ReportedEngine::Muse,
                        id,
                    });
                }
                Ok(None)
            },
        )?;
        // A partial calendar walk cannot prove that an observed UUID is unique.
        if search.partial || search.changed {
            return Ok(Vec::new());
        }
        let mut counts = std::collections::BTreeMap::new();
        for candidate in &candidates {
            *counts
                .entry(candidate.id.as_str().to_owned())
                .or_insert(0usize) += 1;
        }
        if counts.values().any(|count| *count > 1) {
            search.partial = true;
        }
        candidates.retain(|candidate| counts[candidate.id.as_str()] == 1);
        Ok(candidates)
    }

    pub fn resume_record(
        &self,
        context: &Context,
        engine: ReportedEngine,
        id: &ResumeSessionId,
    ) -> Result<Option<ResumeRecord>> {
        context.ensure_live()?;
        if engine.parse_session(id.as_str()).is_none() {
            return Ok(None);
        }
        let mut search = history_search();
        if matches!(engine, ReportedEngine::Grok | ReportedEngine::Cursor) {
            let found = grok_cursor::visit(
                context,
                &mut search,
                if engine == ReportedEngine::Grok {
                    self.grok.as_deref()
                } else {
                    self.cursor.as_deref()
                },
                engine,
                id.as_session_id(),
                super::FILE_BYTES,
                |search, record| {
                    if !record.still_named(context, search)? {
                        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                    }
                    Ok(Some(ResumeRecord {
                        parent: record.parent.path().to_owned(),
                        directory: record.parent.identity(),
                        name: record.name.as_os_str().to_owned(),
                        metadata: record.file.metadata(),
                    }))
                },
            )?;
            if found.is_none() && search.changed {
                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
            }
            return Ok(found);
        }
        if engine == ReportedEngine::Muse {
            let found = muse::visit(
                context,
                &mut search,
                self.muse.as_deref(),
                id.as_session_id(),
                super::FILE_BYTES,
                |search, record| {
                    let n = record.file.metadata().len.min(history::HEADER_BYTES as u64) as usize;
                    let prefix = record.file.read_window_stable(context, 0, n)?;
                    let valid = prefix
                        .split_inclusive(|b| *b == b'\n')
                        .filter_map(|line| line.strip_suffix(b"\n"))
                        .filter_map(crate::parse_line)
                        .any(|row| crate::conversation::muse_matches(&row, id.as_session_id()));
                    if !record.still_named(context, search)? {
                        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                    }
                    if !valid {
                        return Ok(None);
                    }
                    Ok(Some(ResumeRecord {
                        parent: record.parent.path().to_owned(),
                        directory: record.parent.identity(),
                        name: record.name.as_os_str().to_owned(),
                        metadata: record.file.metadata(),
                    }))
                },
            )?;
            if found.is_none() && search.changed {
                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
            }
            return Ok(found);
        }
        if engine == ReportedEngine::Agy {
            let found = agy::visit(
                context,
                &mut search,
                self.agy.as_deref(),
                id.as_session_id(),
                super::FILE_BYTES,
                |search, record| {
                    if !record.still_named(context, search)? {
                        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                    }
                    Ok(Some(ResumeRecord {
                        parent: record.parent.path().to_owned(),
                        directory: record.parent.identity(),
                        name: record.name.as_os_str().to_owned(),
                        metadata: record.file.metadata(),
                    }))
                },
            )?;
            if found.is_none() && search.changed {
                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
            }
            return Ok(found);
        }
        if engine == ReportedEngine::Copilot {
            let found = copilot::visit(
                context,
                &mut search,
                self.copilot.as_deref(),
                id.as_session_id(),
                super::FILE_BYTES,
                |search, record| {
                    let n = record.file.metadata().len.min(history::HEADER_BYTES as u64) as usize;
                    let bytes = record.file.read_window_stable(context, 0, n)?;
                    if !record.still_named(context, search)? {
                        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                    }
                    if !copilot::header_matches(&bytes, id.as_session_id()) {
                        return Ok(None);
                    }
                    Ok(Some(ResumeRecord {
                        parent: record.parent.path().to_owned(),
                        directory: record.parent.identity(),
                        name: record.name.as_os_str().to_owned(),
                        metadata: record.file.metadata(),
                    }))
                },
            )?;
            if found.is_none() && search.changed {
                return Err(Error::new(Kind::IdentityChanged, Stage::Read));
            }
            return Ok(found);
        }
        let ReportedEngine::Core(core) = engine else {
            unreachable!()
        };
        let mut candidates = self.candidates_for(context, &mut search, core)?;
        candidates.retain(|candidate| candidate.engine == engine && candidate.id == *id);
        search.cutoff = None;
        candidates.sort_unstable_by(Candidate::recent_first);
        let bytes = match engine {
            ReportedEngine::Core(Engine::Claude) => 0,
            ReportedEngine::Core(Engine::Codex) => codex::HEADER_BYTES as usize,
            ReportedEngine::Copilot
            | ReportedEngine::Agy
            | ReportedEngine::Muse
            | ReportedEngine::Grok
            | ReportedEngine::Cursor => unreachable!(),
        };
        for candidate in candidates.into_iter().take(HEADERS) {
            if candidate
                .verified_prefix(context, &mut search, bytes)?
                .is_some()
            {
                return Ok(Some(ResumeRecord {
                    parent: candidate.parent,
                    directory: candidate.directory,
                    name: candidate.name,
                    metadata: candidate.metadata,
                }));
            }
        }
        context.ensure_live()?;
        if search.changed {
            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
        }
        Ok(None)
    }
}

fn collect(
    context: &Context,
    search: &mut Search,
    parent: &ParentDir<'_>,
    names: &[OsString],
    engine: Engine,
    candidates: &mut Vec<Candidate>,
) -> Result<bool> {
    for name in names.iter().rev() {
        if !search.within_cutoff() {
            return Ok(true);
        }
        let id = match engine {
            Engine::Claude => name
                .to_str()
                .and_then(|name| name.strip_suffix(".jsonl").and_then(ResumeSessionId::parse)),
            Engine::Codex => codex::history_id(name),
        };
        let Some(id) = id else {
            continue;
        };
        let Some(metadata) = record_metadata(context, search, parent, Path::new(name))? else {
            continue;
        };
        if candidates.len() == CANDIDATES_PER_ENGINE {
            search.partial = true;
            return Ok(true);
        }
        candidates.push(Candidate {
            parent: parent.path().to_owned(),
            directory: parent.identity(),
            name: name.clone(),
            metadata,
            engine: engine.into(),
            id,
        });
    }
    Ok(false)
}

impl Candidate {
    fn recent_first(a: &Self, b: &Self) -> std::cmp::Ordering {
        b.metadata
            .mtime
            .cmp(&a.metadata.mtime)
            .then_with(|| a.engine.as_str().cmp(b.engine.as_str()))
            .then_with(|| a.id.as_str().cmp(b.id.as_str()))
            .then_with(|| a.parent.cmp(&b.parent))
            .then_with(|| a.name.cmp(&b.name))
    }

    fn verified_prefix(
        &self,
        context: &Context,
        search: &mut Search,
        limit: usize,
    ) -> Result<Option<Vec<u8>>> {
        // Reopen the traversed directory and check that it still denotes the
        // enumerated records before using the candidate metadata.
        let parent = search.available(ParentDir::open_exact(context, &self.parent))?;
        let Some(parent) = parent.filter(|parent| parent.identity() == self.directory) else {
            search.partial = true;
            search.changed = true;
            return Ok(None);
        };
        let file = Record::open(
            context,
            search,
            &parent,
            Path::new(&self.name),
            self.metadata,
        );
        let Some(file) = search.available(file)?.flatten() else {
            search.partial = true;
            return Ok(None);
        };
        #[cfg(feature = "test-support")]
        if let Some(action) = search.after_catalogue_open.take() {
            action(context);
        }
        let count = self.metadata.len.min(limit as u64) as usize;
        let Some(prefix) = search.available(file.file.read_window_stable(context, 0, count))?
        else {
            search.partial = true;
            return Ok(None);
        };
        if self.engine == ReportedEngine::Core(Engine::Codex) {
            let header = &prefix[..prefix.len().min(codex::HEADER_BYTES as usize)];
            if !codex_session_matches(header, self.id.as_str()) {
                search.partial = true;
                return Ok(None);
            }
        }
        if self.engine == ReportedEngine::Muse
            && !prefix
                .split_inclusive(|b| *b == b'\n')
                .filter_map(|line| line.strip_suffix(b"\n"))
                .filter_map(crate::parse_line)
                .any(|row| crate::conversation::muse_matches(&row, self.id.as_session_id()))
        {
            search.partial = true;
            return Ok(None);
        }
        if self.engine == ReportedEngine::Copilot
            && !copilot::header_matches(&prefix, self.id.as_session_id())
        {
            search.partial = true;
            return Ok(None);
        }
        if !file.still_named(context, search)? {
            search.changed = true;
            return Ok(None);
        }
        context.ensure_live()?;
        Ok(Some(prefix))
    }

    fn grok_cwd(&self, context: &Context, search: &mut Search) -> Result<Option<String>> {
        let Some(group) = self.parent.parent() else {
            return Ok(None);
        };
        if let Some(cwd) = group
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(percent_decode)
            .and_then(valid_cwd)
        {
            return Ok(Some(cwd));
        }
        let Some(parent) = search.available(ParentDir::open_exact(context, group))? else {
            return Ok(None);
        };
        let policy = sodashitsu_persist::file::ReadPolicy::private(4096)?;
        let Some(file) = search.available(sodashitsu_persist::file::BoundedFile::open_at(
            context,
            &parent,
            Path::new(".cwd"),
            policy,
        ))?
        else {
            return Ok(None);
        };
        let metadata = file.metadata();
        if metadata.links != 1 {
            search.partial = true;
            return Ok(None);
        }
        let Some(bytes) = search.available(file.read_stable(context))? else {
            return Ok(None);
        };
        parent.verify_current(context)?;
        if parent.entry_metadata(context, Path::new(".cwd"))? != metadata {
            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
        }
        Ok(std::str::from_utf8(&bytes)
            .ok()
            .and_then(|s| valid_cwd(s.to_owned())))
    }

    fn row(self, context: &Context, search: &mut Search) -> Result<Option<Session>> {
        let Some(prefix) = self.verified_prefix(context, search, history::HEADER_BYTES)? else {
            return Ok(None);
        };
        let head = history::header(self.engine, self.id.as_session_id(), &prefix);
        let cwd = if self.engine == ReportedEngine::Grok {
            self.grok_cwd(context, search)?
        } else {
            head.cwd
        };
        let (seconds, nanos) = self.metadata.mtime;
        let updated_at = seconds
            .saturating_mul(1000)
            .saturating_add(nanos / 1_000_000);
        Ok(Some(Session {
            engine: self.engine,
            session_id: self.id,
            title: head.title,
            cwd,
            updated_at,
        }))
    }
}

fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = |c: u8| match c {
                b'0'..=b'9' => Some(c - b'0'),
                b'a'..=b'f' => Some(c - b'a' + 10),
                b'A'..=b'F' => Some(c - b'A' + 10),
                _ => None,
            };
            output.push(hex(*bytes.get(i + 1)?)? * 16 + hex(*bytes.get(i + 2)?)?);
            i += 3;
        } else {
            output.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(output).ok()
}
fn valid_cwd(value: String) -> Option<String> {
    let text = value.trim();
    let bytes = text.as_bytes();
    let absolute = text.starts_with('/')
        || text.starts_with("\\\\")
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'/' | b'\\'));
    (absolute && text.encode_utf16().count() <= 4096 && !text.chars().any(char::is_control))
        .then(|| text.to_owned())
}

#[cfg(test)]
mod tests;
