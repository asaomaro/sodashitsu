use super::*;
use sodashitsu_persist::file::DirectoryNames;
pub fn search(
    context: &Context,
    project: &ProjectSpec,
    path: &RelativePath,
    query: &Query,
    mode: SearchMode,
    case_sensitive: bool,
    cutoff: Instant,
) -> Result<SearchReply> {
    search_project(
        context,
        project,
        None,
        path,
        query,
        mode,
        case_sensitive,
        cutoff,
    )
}

/// Search from the same bound root across all directory and file visits.
pub fn search_scoped(
    context: &Context,
    root: &Path,
    expected: &ProjectInstance,
    path: &RelativePath,
    query: &Query,
    mode: SearchMode,
    case_sensitive: bool,
    cutoff: Instant,
) -> Result<SearchReply> {
    let pinned = open_project(context, root).map_err(scoped_root_error)?;
    with_scoped_root(context, pinned, expected, |context, pinned| {
        let project = ProjectSpec {
            root: root.to_owned(),
            identity: pinned.identity(),
        };
        let invalidated = AtomicBool::new(false);
        let scoped = Scoped {
            root: &pinned,
            invalidated: &invalidated,
        };
        search_project(
            context,
            &project,
            Some(scoped),
            path,
            query,
            mode,
            case_sensitive,
            cutoff,
        )
    })
}

struct Scoped<'a> {
    root: &'a ParentDir<'a>,
    invalidated: &'a AtomicBool,
}

fn search_project<'a>(
    context: &'a Context,
    project: &'a ProjectSpec,
    scoped: Option<Scoped<'a>>,
    path: &RelativePath,
    query: &Query,
    mode: SearchMode,
    case_sensitive: bool,
    cutoff: Instant,
) -> Result<SearchReply> {
    let mut search = Search::new(
        context,
        project,
        scoped,
        query,
        mode,
        case_sensitive,
        cutoff,
    );
    let walked = search.walk(path);
    search.check_directories()?;
    walked?;
    let parents = search.directories(&[])?;
    verify(context, &parents)?;
    SearchReply::new(search.matches, search.limited, search.skipped)
}
struct Search<'a> {
    context: &'a Context,
    project: &'a ProjectSpec,
    scoped: Option<Scoped<'a>>,
    needle: String,
    mode: SearchMode,
    case_sensitive: bool,
    cutoff: Instant,
    visited: usize,
    skipped: u32,
    limited: bool,
    matches: Vec<Match>,
}
impl<'a> Search<'a> {
    fn new(
        context: &'a Context,
        project: &'a ProjectSpec,
        scoped: Option<Scoped<'a>>,
        query: &Query,
        mode: SearchMode,
        case_sensitive: bool,
        cutoff: Instant,
    ) -> Self {
        Self {
            context,
            project,
            scoped,
            needle: if case_sensitive {
                query.as_str().to_owned()
            } else {
                query.as_str().to_lowercase()
            },
            mode,
            case_sensitive,
            cutoff,
            visited: 0,
            skipped: 0,
            limited: false,
            matches: Vec::new(),
        }
    }

    fn check_directories(&self) -> Result<()> {
        if let Some(scoped) = &self.scoped
            && scoped.invalidated.load(Ordering::Relaxed)
        {
            scoped
                .root
                .verify_current(self.context)
                .map_err(persistence)?;
            return Err(Error::Changed);
        }
        Ok(())
    }

    fn directories(&self, parts: &[&str]) -> Result<Vec<ParentDir<'a>>> {
        match &self.scoped {
            Some(scoped) => {
                let root = scoped.root.duplicate(self.context).map_err(persistence)?;
                let directories =
                    child_directories(self.context, root, parts, Some(scoped.invalidated))?;
                verify(self.context, &directories)?;
                Ok(directories)
            }
            None => parents(self.context, self.project, parts),
        }
    }

    fn read_text(&self, directory: &ParentDir<'_>, name: &Path, listed: Metadata) -> Result<Text> {
        let (metadata, bytes) = read_stable_at(self.context, directory, name, limits::TEXT_BYTES)?;
        if metadata != listed
            || directory
                .entry_metadata(self.context, name)
                .map_err(persistence)?
                != metadata
        {
            return Err(Error::Changed);
        }
        Text::parse(std::str::from_utf8(&bytes).map_err(|_| Error::Invalid)?)
    }

    fn done(&mut self) -> Result<bool> {
        self.context.ensure_live().map_err(persistence)?;
        self.check_directories()?;
        if self.visited >= limits::VISITS
            || self.matches.len() >= limits::SEARCH_MATCHES
            || Instant::now() >= self.cutoff
        {
            self.limited = true;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    fn contains(&self, text: &str) -> bool {
        if self.case_sensitive {
            text.contains(&self.needle)
        } else {
            text.to_lowercase().contains(&self.needle)
        }
    }
    fn walk(&mut self, path: &RelativePath) -> Result<()> {
        if self.done()? {
            return Ok(());
        }
        let parts: Vec<_> = path.components().collect();
        let mut directories = self.directories(&parts)?;
        let directory = directories.pop().expect("search directory");
        drop(directories);
        self.walk_directory(path, 0, &directory)
    }

    fn walk_directory(
        &mut self,
        path: &RelativePath,
        depth: usize,
        directory: &ParentDir<'a>,
    ) -> Result<()> {
        if self.done()? {
            return Ok(());
        }
        let names = directory
            .names(
                self.context,
                limits::VISITS - self.visited,
                limits::LIST_NAME_BYTES,
                self.cutoff,
            )
            .map_err(persistence)?;
        // Keep one descriptor per active recursion level, shared by enumeration,
        // entry inspection, text reads and child directory opens.
        self.walk_entries(path, depth, directory, names)
    }

    fn walk_entries(
        &mut self,
        path: &RelativePath,
        depth: usize,
        directory: &ParentDir<'a>,
        names: DirectoryNames,
    ) -> Result<()> {
        self.limited |= names.limited;
        for raw in names.names {
            if self.done()? {
                break;
            }
            self.visited += 1;
            let Some(name) = raw.to_str().and_then(|s| Name::parse(s).ok()) else {
                self.skipped += 1;
                continue;
            };
            if name.as_str() == "node_modules" {
                self.skipped += 1;
                continue;
            }
            let joined = if path.is_root() {
                name.as_str().to_owned()
            } else {
                format!("{}/{}", path.as_str(), name.as_str())
            };
            let file = match FilePath::parse(&joined) {
                Ok(file) => file,
                Err(e) => {
                    self.limited |= e == Error::Limit;
                    self.skipped += 1;
                    continue;
                }
            };
            let name = Path::new(name.as_str());
            let metadata = directory.entry_metadata(self.context, name);
            self.check_directories()?;
            let metadata = match metadata {
                Ok(m) => m,
                Err(e)
                    if matches!(
                        persistence(e),
                        Error::Cancelled | Error::TimedOut | Error::Internal
                    ) =>
                {
                    return Err(persistence(e));
                }
                Err(_) => {
                    self.skipped += 1;
                    continue;
                }
            };
            if metadata.file_type == FileType::Directory {
                if depth == limits::SEARCH_DEPTH {
                    self.limited = true;
                    self.skipped += 1;
                    continue;
                }
                let walked = (|| {
                    let child = match &self.scoped {
                        Some(scoped) => ParentDir::open_child_observed(
                            self.context,
                            directory,
                            name,
                            scoped.invalidated,
                        ),
                        None => ParentDir::open_child(self.context, directory, name),
                    }
                    .map_err(persistence)?;
                    if child.identity() != metadata.identity {
                        if let Some(scoped) = &self.scoped {
                            scoped.invalidated.store(true, Ordering::Relaxed);
                        }
                        return Err(Error::Changed);
                    }
                    self.walk_directory(&file.relative(), depth + 1, &child)
                })();
                self.check_directories()?;
                match walked {
                    Ok(()) => {}
                    Err(Error::Changed) if self.scoped.is_some() => return Err(Error::Changed),
                    Err(e) if matches!(e, Error::Cancelled | Error::TimedOut | Error::Internal) => {
                        return Err(e);
                    }
                    Err(_) => self.skipped += 1,
                }
            } else if metadata.file_type == FileType::Regular && metadata.links == 1 {
                if self.mode == SearchMode::Name {
                    if self.contains(file.as_str()) {
                        self.matches.push(Match::new(file, None, None)?);
                    }
                } else {
                    let text = self.read_text(directory, name, metadata);
                    self.check_directories()?;
                    let text = match text {
                        Ok(text) => text,
                        Err(e)
                            if matches!(
                                e,
                                Error::Cancelled | Error::TimedOut | Error::Internal
                            ) =>
                        {
                            return Err(e);
                        }
                        Err(_) => {
                            self.skipped += 1;
                            continue;
                        }
                    };
                    for (line, text) in text.as_str().lines().enumerate() {
                        // A very long file must also honor the soft deadline.
                        if self.done()? {
                            break;
                        }
                        if self.contains(text) {
                            let mut end = text.len().min(limits::SNIPPET_BYTES);
                            while !text.is_char_boundary(end) {
                                end -= 1;
                            }
                            self.matches.push(Match::new(
                                file.clone(),
                                Some((line + 1) as u32),
                                Some(Snippet::parse(&text[..end])?),
                            )?);
                        }
                    }
                }
            } else {
                self.skipped += 1;
            }
        }
        directory.verify_current(self.context).map_err(persistence)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::tests::{Temp, run};
    use super::*;
    use std::{fs, time::Duration};

    #[tokio::test]
    async fn scoped_search_keeps_name_and_content_rules_and_refuses_a_replaced_root() {
        let temp = Temp::new();
        let root = temp.0.join("original");
        fs::create_dir_all(root.join("docs/folder")).unwrap();
        fs::write(
            root.join("docs/folder/NOTE.md"),
            "first line\nneedle as content",
        )
        .unwrap();
        fs::write(root.join("outside"), "needle outside scope").unwrap();
        run(move |context| {
            let project = project(context, &root)?;
            let expected = project_instance(context, &root)?;
            let path = RelativePath::parse("docs")?;
            let cutoff = Instant::now() + Duration::from_secs(1);
            for (mode, query) in [(SearchMode::Name, "note"), (SearchMode::Text, "NEEDLE")] {
                let query = Query::parse(query)?;
                let bound = search_scoped(
                    context, &root, &expected, &path, &query, mode, false, cutoff,
                )?;
                let current = search(context, &project, &path, &query, mode, false, cutoff)?;
                assert_eq!(bound.encode()?, current.encode()?);
                assert_eq!(bound.matches().len(), 1);
                assert_eq!(bound.matches()[0].path().as_str(), "docs/folder/NOTE.md");
            }
            let previous = root.with_extension("previous");
            fs::rename(&root, previous).unwrap();
            fs::create_dir_all(root.join("docs")).unwrap();
            fs::write(root.join("docs/NOTE.md"), "replacement").unwrap();
            assert_eq!(
                search_scoped(
                    context,
                    &root,
                    &expected,
                    &path,
                    &Query::parse("note")?,
                    SearchMode::Name,
                    false,
                    cutoff
                )
                .unwrap_err(),
                Error::Stale
            );
            Ok(())
        })
        .await
        .0
        .unwrap();
    }

    #[tokio::test]
    async fn scoped_search_remembers_a_child_name_mismatch_after_the_root_returns() {
        let temp = Temp::new();
        let root = temp.0.join("project");
        let previous = temp.0.join("previous");
        let replacement = temp.0.join("replacement");
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::write(root.join("docs/note"), "fixture").unwrap();

        run(move |context| {
            let original = project(context, &root)?;
            let pinned = open_project(context, &root)?;
            let observed = AtomicBool::new(false);
            let scope = Scoped {
                root: &pinned,
                invalidated: &observed,
            };
            let search = Search::new(
                context,
                &original,
                Some(scope),
                &Query::parse("fixture")?,
                SearchMode::Text,
                true,
                Instant::now() + Duration::from_secs(1),
            );
            let directories = search.directories(&["docs"])?;
            let child = directories.last().expect("docs");
            fs::rename(&root, &previous).unwrap();
            fs::create_dir_all(root.join("docs")).unwrap();
            assert!(child.entry_metadata(context, Path::new("note")).is_err());
            fs::rename(&root, &replacement).unwrap();
            fs::rename(&previous, &root).unwrap();
            assert_eq!(search.check_directories(), Err(Error::Changed));
            Ok(())
        })
        .await
        .0
        .unwrap();
    }

    #[tokio::test]
    async fn scoped_search_cannot_switch_children_after_enumerating_names() {
        let temp = Temp::new();
        let root = temp.0.join("project");
        let directory = root.join("docs");
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("note"), "needle original").unwrap();

        run(move |context| {
            let original = project(context, &root)?;
            let pinned = open_project(context, &root)?;
            let observed = AtomicBool::new(false);
            let mut search = Search::new(
                context,
                &original,
                Some(Scoped {
                    root: &pinned,
                    invalidated: &observed,
                }),
                &Query::parse("needle")?,
                SearchMode::Text,
                true,
                Instant::now() + Duration::from_secs(1),
            );
            let directories = search.directories(&["docs"])?;
            let child = directories.last().expect("docs");
            let names = child
                .names(context, 4, 128, search.cutoff)
                .map_err(persistence)?;
            assert_eq!(names.names, ["note"]);
            fs::rename(&directory, temp.0.join("previous")).unwrap();
            fs::create_dir(&directory).unwrap();
            fs::write(directory.join("note"), "needle replacement").unwrap();
            pinned.verify_current(context).map_err(persistence)?;

            assert_eq!(
                search.walk_entries(&RelativePath::parse("docs")?, 0, child, names),
                Err(Error::Changed)
            );
            assert!(observed.load(Ordering::Relaxed));
            assert!(search.matches.is_empty());
            Ok(())
        })
        .await
        .0
        .unwrap();
    }
}
