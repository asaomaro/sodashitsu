use super::*;
pub fn search(
    context: &Context,
    project: &ProjectSpec,
    path: &RelativePath,
    query: &Query,
    mode: SearchMode,
    case_sensitive: bool,
    cutoff: Instant,
) -> Result<SearchReply> {
    let mut search = Search {
        context,
        project,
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
    };
    search.walk(path, 0)?;
    let parents = parents(context, project, &[])?;
    verify(context, &parents)?;
    SearchReply::new(search.matches, search.limited, search.skipped)
}
struct Search<'a> {
    context: &'a Context,
    project: &'a ProjectSpec,
    needle: String,
    mode: SearchMode,
    case_sensitive: bool,
    cutoff: Instant,
    visited: usize,
    skipped: u32,
    limited: bool,
    matches: Vec<Match>,
}
impl Search<'_> {
    fn done(&mut self) -> Result<bool> {
        self.context.ensure_live().map_err(persistence)?;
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
    fn walk(&mut self, path: &RelativePath, depth: usize) -> Result<()> {
        if self.done()? {
            return Ok(());
        }
        // Release parent descriptors before descending. Recursive frames retain
        // only bounded names; they do not retain a quadratic number of fds.
        let names = {
            let parts: Vec<_> = path.components().collect();
            let parents = parents(self.context, self.project, &parts)?;
            let names = parents
                .last()
                .expect("root")
                .names(
                    self.context,
                    limits::VISITS - self.visited,
                    limits::LIST_NAME_BYTES,
                    self.cutoff,
                )
                .map_err(persistence)?;
            verify(self.context, &parents)?;
            names
        };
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
            let metadata = {
                let parts: Vec<_> = path.components().collect();
                let parents = parents(self.context, self.project, &parts)?;
                let result = parents
                    .last()
                    .expect("root")
                    .entry_metadata(self.context, Path::new(name.as_str()));
                verify(self.context, &parents)?;
                result
            };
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
                // An unreadable child is explicitly skipped, while a stale root
                // is caught by the final project verification.
                match self.walk(&file.relative(), depth + 1) {
                    Ok(()) => {}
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
                    let text = match read(self.context, self.project, &file) {
                        Ok(value) => value.text,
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
        Ok(())
    }
}
