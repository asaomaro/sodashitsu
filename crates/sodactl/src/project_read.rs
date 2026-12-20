use crate::Failure;
use sodashitsu_protocol::pane_invocation::{Operation, project_read};
use sodashitsu_protocol::work_memory::Action as MemoryAction;
use sodashitsu_tasks::machine_operator::{project_memory, project_skill};
use sodashitsu_workspace_files::{
    FilePath, GitDiffMode, GitObjectId, Id, RelativePath, SearchMode, Text, Version, limits,
    operator_search::Filter, pane_edit, pane_git_commit_diff, pane_git_history, pane_git_status,
    pane_git_worktree_diff, pane_listing, pane_search,
};
use std::{ffi::OsString, io::Read};

#[cfg(target_os = "linux")]
pub(super) use linux::{observe_edit, observe_files, observe_git, observe_memory, observe_skill};

mod skill;

#[cfg(target_os = "linux")]
pub(super) enum FileObservation {
    Read(String),
    List(RelativePath),
    Search(Filter),
}

#[cfg(target_os = "linux")]
pub(super) enum GitObservation {
    Status,
    History,
    CommitDiff(pane_git_commit_diff::Selection),
    WorktreeDiff(pane_git_worktree_diff::Selection),
}

enum Query<'a> {
    Read(&'a str),
    List(RelativePath),
    Search(Filter),
    Edit(pane_edit::Request),
    Skill(project_skill::Operation),
    Memory(MemoryAction),
    GitHistory,
    GitStatus,
    GitCommitDiff(pane_git_commit_diff::Selection),
    GitWorktreeDiff(pane_git_worktree_diff::Selection),
}

impl<'a> Query<'a> {
    fn parse(args: &'a [OsString], stdin: impl Read) -> Result<Self, Failure> {
        match args {
            [skill, rest @ ..] if skill == "skill" => skill::parse(rest).map(Self::Skill),
            [memory, rest @ ..] if memory == "memory" => {
                Self::memory(rest, stdin).map(Self::Memory)
            }
            [git, history] if git == "git" && history == "history" => Ok(Self::GitHistory),
            [git, status] if git == "git" && status == "status" => Ok(Self::GitStatus),
            [git, diff, options @ ..] if git == "git" && diff == "diff" => Self::git_diff(options),
            [git, show, commit, options @ ..] if git == "git" && show == "show" => {
                Self::git_show(commit, options)
            }
            [git, ..] if git == "git" => Err(Failure::input(
                "expected sodactl work git status, history, diff [--staged] [--path FILE | --path=FILE], or show COMMIT [--path FILE | --path=FILE]",
            )),
            [file, search, rest @ ..] if file == "file" && search == "search" => {
                Self::search(rest).map(Self::Search)
            }
            [file, read, option, path]
                if file == "file" && read == "read" && option == "--path" =>
            {
                let path = path
                    .to_str()
                    .filter(|path| project_read::valid_path(path))
                    .ok_or_else(|| {
                        Failure::input("path must be a project-relative UTF-8 file path")
                    })?;
                Ok(Self::Read(path))
            }
            [file, read, edit, option, path]
                if file == "file" && read == "read" && edit == "--edit" && option == "--path" =>
            {
                Self::edit_read(path)
            }
            [file, read, option, path, edit]
                if file == "file" && read == "read" && option == "--path" && edit == "--edit" =>
            {
                Self::edit_read(path)
            }
            [file, write, options @ ..] if file == "file" && write == "write" => {
                Self::edit(pane_edit::Kind::Save, options, stdin)
            }
            [file, status, options @ ..] if file == "file" && status == "status" => {
                Self::edit(pane_edit::Kind::Status, options, stdin)
            }
            [file, list] if file == "file" && list == "list" => {
                Ok(Self::List(RelativePath::parse("").expect("project root")))
            }
            [file, list, option, path]
                if file == "file" && list == "list" && option == "--path" =>
            {
                let path = path.to_str().and_then(pane_listing::path).ok_or_else(|| {
                    Failure::input("path must be a project-relative UTF-8 directory")
                })?;
                Ok(Self::List(path))
            }
            _ => Err(Failure::input(
                "expected sodactl work file read, write, status, list, or search",
            )),
        }
    }

    fn memory(rest: &[OsString], mut stdin: impl Read) -> Result<MemoryAction, Failure> {
        use sodashitsu_protocol::work_memory::{ContentVersion, Name, Text};
        match rest {
            [op] if op == "list" => Ok(MemoryAction::List),
            [op, flag, name] if op == "read" && flag == "--name" => {
                let raw = name
                    .to_str()
                    .ok_or_else(|| Failure::input("memory name must be UTF-8"))?;
                let parsed =
                    Name::new(raw.to_owned()).map_err(|_| Failure::input("invalid memory name"))?;
                Ok(MemoryAction::Read { name: parsed })
            }
            [op, name] if op == "read" && !name.to_str().is_some_and(|s| s.starts_with('-')) => {
                let raw = name
                    .to_str()
                    .ok_or_else(|| Failure::input("memory name must be UTF-8"))?;
                let parsed =
                    Name::new(raw.to_owned()).map_err(|_| Failure::input("invalid memory name"))?;
                Ok(MemoryAction::Read { name: parsed })
            }
            [op, options @ ..] if op == "write" => {
                let mut name: Option<String> = None;
                let mut expected_version: Option<String> = None;
                let mut text_opt: Option<String> = None;
                let mut iter = options.iter();
                while let Some(arg) = iter.next() {
                    match arg.to_str() {
                        Some("--name") => {
                            name = iter.next().and_then(|v| v.to_str()).map(str::to_owned);
                        }
                        Some("--expected-version") => {
                            expected_version =
                                iter.next().and_then(|v| v.to_str()).map(str::to_owned);
                        }
                        Some("--text") => {
                            text_opt = iter.next().and_then(|v| v.to_str()).map(str::to_owned);
                        }
                        _ => return Err(Failure::input("invalid work memory write option")),
                    }
                }
                let raw_name = name.ok_or_else(|| Failure::input("--name is required"))?;
                let parsed_name =
                    Name::new(raw_name).map_err(|_| Failure::input("invalid memory name"))?;
                let version = expected_version
                    .map(|v| {
                        ContentVersion::new(v)
                            .map_err(|_| Failure::input("invalid expected version"))
                    })
                    .transpose()?;
                let raw_text = match text_opt {
                    Some(t) => t,
                    None => {
                        let mut buf = String::new();
                        stdin.read_to_string(&mut buf).map_err(Failure::io)?;
                        buf
                    }
                };
                let parsed_text = Text::new(raw_text)
                    .map_err(|_| Failure::input("memory text exceeds limit or is invalid"))?;
                Ok(MemoryAction::Write {
                    name: parsed_name,
                    expected_version: version,
                    text: parsed_text,
                })
            }
            _ => Err(Failure::input(
                "expected sodactl work memory list, read --name NAME, or write --name NAME [--expected-version V] [--text TEXT]",
            )),
        }
    }

    fn git_diff(options: &[OsString]) -> Result<Self, Failure> {
        let mut mode = GitDiffMode::Unstaged;
        let mut path = None;
        let mut options = options.iter();
        while let Some(option) = options.next() {
            let value = match option.to_str() {
                Some("--staged") if mode == GitDiffMode::Unstaged => {
                    mode = GitDiffMode::Staged;
                    continue;
                }
                Some("--path") if path.is_none() => options
                    .next()
                    .and_then(|path| path.to_str())
                    .filter(|path| !path.starts_with('-')),
                Some(option) if path.is_none() && option.starts_with("--path=") => {
                    option.strip_prefix("--path=")
                }
                _ => return Err(Failure::input("unknown or duplicate git diff option")),
            };
            path = Some(Self::relative_git_file(value)?);
        }
        Ok(Self::GitWorktreeDiff(pane_git_worktree_diff::Selection {
            mode,
            path,
        }))
    }

    fn git_show(commit: &OsString, options: &[OsString]) -> Result<Self, Failure> {
        let commit_id = commit
            .to_str()
            .and_then(|id| GitObjectId::parse(id).ok())
            .ok_or_else(|| {
                Failure::input("git show requires a complete SHA-1 or SHA-256 commit ID")
            })?;
        let path = match options {
            [] => None,
            [flag, file] if flag == "--path" => Some(Self::relative_git_file(
                file.to_str().filter(|name| !name.starts_with('-')),
            )?),
            [option]
                if option
                    .to_str()
                    .is_some_and(|value| value.starts_with("--path=")) =>
            {
                Some(Self::relative_git_file(
                    option
                        .to_str()
                        .and_then(|value| value.strip_prefix("--path=")),
                )?)
            }
            _ => return Err(Failure::input("unknown or duplicate git show option")),
        };
        Ok(Self::GitCommitDiff(pane_git_commit_diff::Selection {
            commit_id,
            path,
        }))
    }

    fn relative_git_file(value: Option<&str>) -> Result<FilePath, Failure> {
        value.and_then(|path| FilePath::parse(path).ok()).ok_or_else(|| {
            Failure::input(
                "path must be a project-relative UTF-8 file path; use --path=FILE for paths starting with '-'",
            )
        })
    }

    fn edit_read(path: &OsString) -> Result<Self, Failure> {
        path.to_str()
            .and_then(pane_edit::path)
            .map(pane_edit::Request::Read)
            .map(Self::Edit)
            .ok_or_else(|| Failure::input("path must be a project-relative UTF-8 file path"))
    }

    fn edit(
        kind: pane_edit::Kind,
        options: &[OsString],
        stdin: impl Read,
    ) -> Result<Self, Failure> {
        let mut path = None;
        let mut document = None;
        let mut version = None;
        let pairs = options.chunks_exact(2);
        if !pairs.remainder().is_empty() {
            return Err(Failure::input("missing file edit option value"));
        }
        for pair in pairs {
            let slot = match pair[0].to_str() {
                Some("--path") => &mut path,
                Some("--document-id") => &mut document,
                Some("--version") if kind == pane_edit::Kind::Save => &mut version,
                _ => return Err(Failure::input("unknown file edit option")),
            };
            let value = pair[1]
                .to_str()
                .ok_or_else(|| Failure::input("file edit options must be UTF-8"))?;
            if slot.replace(value).is_some() {
                return Err(Failure::input("duplicate file edit option"));
            }
        }
        let path = path.and_then(pane_edit::path).ok_or_else(|| {
            Failure::input("file edit requires --path with a project-relative UTF-8 file path")
        })?;
        let document_id = document
            .and_then(|s| Id::parse(s).ok())
            .ok_or_else(|| Failure::input("file edit requires --document-id with a full UUID"))?;
        if kind == pane_edit::Kind::Status {
            return Ok(Self::Edit(pane_edit::Request::Status { path, document_id }));
        }
        let version = version
            .and_then(|s| Version::parse(s).ok())
            .ok_or_else(|| Failure::input("write requires --version with the file SHA-256"))?;
        let mut bytes = Vec::new();
        stdin
            .take(limits::TEXT_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(Failure::io)?;
        let text = String::from_utf8(bytes)
            .ok()
            .and_then(|s| Text::try_from(s).ok())
            .ok_or_else(|| Failure::input("write input must be UTF-8 text of at most 512 KiB"))?;
        Ok(Self::Edit(pane_edit::Request::Save {
            path,
            document_id,
            version,
            text,
        }))
    }

    fn search(mut args: &[OsString]) -> Result<Filter, Failure> {
        let mut path = None;
        let mut query = None;
        let mut mode = None;
        let mut case_sensitive = false;
        while let Some((option, rest)) = args.split_first() {
            args = rest;
            if option == "--case-sensitive" {
                if case_sensitive {
                    return Err(Failure::input("duplicate search option"));
                }
                case_sensitive = true;
                continue;
            }
            let slot = match option.to_str() {
                Some("--path") => &mut path,
                Some("--query") => &mut query,
                Some("--mode") => &mut mode,
                _ => return Err(Failure::input("unknown search option")),
            };
            let (value, rest) = args
                .split_first()
                .ok_or_else(|| Failure::input("missing search option value"))?;
            let value = value
                .to_str()
                .ok_or_else(|| Failure::input("search options must be UTF-8"))?;
            if slot.replace(value).is_some() {
                return Err(Failure::input("duplicate search option"));
            }
            args = rest;
        }
        let mode = match mode.unwrap_or("text") {
            "name" => SearchMode::Name,
            "text" => SearchMode::Text,
            _ => return Err(Failure::input("search mode must be name or text")),
        };
        let query = query.ok_or_else(|| Failure::input("search requires --query QUERY"))?;
        Filter::new(path.unwrap_or(""), query, mode, case_sensitive).ok_or_else(|| {
            Failure::input("search requires a bounded relative path and nonempty query")
        })
    }

    fn encode(&self) -> Option<Vec<u8>> {
        match self {
            Self::Read(path) => project_read::encode_request(path),
            Self::List(path) => pane_listing::encode_request(path),
            Self::Search(filter) => pane_search::encode_request(filter),
            Self::Edit(request) => request.encode(),
            Self::Skill(operation) => project_skill::pane::encode_request(operation).ok(),
            Self::Memory(action) => project_memory::pane::encode_request(action).ok(),
            Self::GitHistory => Some(pane_git_history::REQUEST.to_vec()),
            Self::GitStatus => Some(pane_git_status::REQUEST.to_vec()),
            Self::GitCommitDiff(selection) => selection.encode_request(),
            Self::GitWorktreeDiff(selection) => selection.encode_request(),
        }
    }

    fn operation(&self) -> Operation {
        match self {
            Self::Read(_) => Operation::ProjectRead,
            Self::List(_) => Operation::ProjectList,
            Self::Search(_) => Operation::ProjectSearch,
            Self::GitHistory => Operation::ProjectGitHistory,
            Self::GitStatus => Operation::ProjectGitStatus,
            Self::GitCommitDiff(_) => Operation::ProjectGitCommitDiff,
            Self::GitWorktreeDiff(_) => Operation::ProjectGitWorktreeDiff,
            Self::Skill(_) => Operation::ProjectSkill,
            Self::Memory(action) => project_memory::Kind::for_action(action).pane_operation(),
            Self::Edit(request) => match request.kind() {
                pane_edit::Kind::Read => Operation::ProjectEditRead,
                pane_edit::Kind::Save => Operation::ProjectEditSave,
                pane_edit::Kind::Status => Operation::ProjectEditStatus,
            },
        }
    }

    fn reply_bytes(&self) -> usize {
        match self {
            Self::Search(_) => pane_search::REPLY_LINE_BYTES,
            Self::GitHistory => pane_git_history::REPLY_LINE_BYTES,
            Self::GitStatus => pane_git_status::REPLY_LINE_BYTES,
            Self::GitCommitDiff(_) => pane_git_commit_diff::REPLY_LINE_BYTES,
            Self::GitWorktreeDiff(_) => pane_git_worktree_diff::REPLY_LINE_BYTES,
            Self::Edit(request) => request.kind().reply_line_bytes(),
            Self::Skill(_) => project_skill::pane::REPLY_LINE_BYTES,
            Self::Memory(_) => project_memory::pane::REPLY_LINE_BYTES,
            _ => project_read::REPLY_LINE_BYTES,
        }
    }

    fn output(&self, line: &[u8]) -> Option<Result<serde_json::Value, &'static str>> {
        let result = match self {
            Self::Read(path) => {
                let text = project_read::parse_reply(path, line)?;
                Some(serde_json::json!({"path":path,"text":text}))
            }
            Self::List(path) => serde_json::to_value(pane_listing::parse_reply(path, line)?).ok(),
            Self::Search(filter) => {
                serde_json::to_value(pane_search::parse_reply(filter, line)?).ok()
            }
            Self::GitHistory => Some(pane_git_history::parse_reply(line)?.to_value()),
            Self::GitStatus => Some(pane_git_status::parse_reply(line)?.to_value()),
            Self::GitCommitDiff(selection) => {
                let mut output = selection.parse_reply(line)?.to_value();
                output["commit_id"] = serde_json::json!(selection.commit_id);
                output["path"] = serde_json::json!(selection.path);
                Some(output)
            }
            Self::GitWorktreeDiff(selection) => {
                let mut output = selection.parse_reply(line)?.to_value();
                output["mode"] = serde_json::json!(selection.mode);
                output["path"] = serde_json::json!(selection.path);
                Some(output)
            }
            Self::Skill(operation) => Some(
                project_skill::pane::parse_reply(operation, line)
                    .ok()?
                    .to_value(),
            ),
            Self::Memory(action) => {
                return Some(
                    match project_memory::pane::parse_reply(action, line).ok()? {
                        Ok(reply) => {
                            let (_, fields) = reply.to_fields().ok()?;
                            Ok(serde_json::Value::Object(fields))
                        }
                        Err(reason) => Err(reason.code()),
                    },
                );
            }
            Self::Edit(request) => match pane_edit::Reply::parse_for(request, line)? {
                pane_edit::Reply::Read {
                    path,
                    document_id,
                    version,
                    text,
                } => Some(
                    serde_json::json!({"path":path,"document_id":document_id,"version":version,"text":text}),
                ),
                pane_edit::Reply::Status(status) => serde_json::to_value(status).ok(),
            },
        };
        result.map(Ok)
    }

    fn saves(&self) -> bool {
        matches!(
            self,
            Self::Edit(pane_edit::Request::Save { .. }) | Self::Memory(MemoryAction::Write { .. })
        )
    }
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let query = Query::parse(args, std::io::stdin().lock())?;
    #[cfg(target_os = "linux")]
    return linux::run(query);
    #[cfg(not(target_os = "linux"))]
    {
        Err(query.error("current operator pane requires Linux"))
    }
}

impl Query<'_> {
    fn error(&self, message: &'static str) -> Failure {
        Failure {
            name: match self {
                Self::Edit(_) => "ProjectEditError",
                Self::Skill(_) => "ProjectSkillError",
                Self::Memory(_) => "ProjectMemoryError",
                Self::GitHistory => "ProjectGitHistoryError",
                Self::GitStatus => "ProjectGitStatusError",
                Self::GitCommitDiff(_) => "ProjectGitCommitDiffError",
                Self::GitWorktreeDiff(_) => "ProjectGitDiffError",
                _ => "ProjectReadError",
            },
            message: message.into(),
            code: 1,
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{
        Failure, FileObservation, GitObservation, MemoryAction, Query, pane_edit, project_read,
        project_skill,
    };
    use crate::{pane_invocation::linux::scope, project_transport};
    use serde_json::Value;
    use sodashitsu_protocol::pane_invocation::{Failure as Rejection, Reply, Request};
    use std::io::{self, Write};
    use tokio::{net::unix::SocketAddr, time::Instant};

    pub(super) fn run(query: Query<'_>) -> Result<(), Failure> {
        let (address, request, body) = prepare(&query)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| query.error("project file client could not start"))?;
        let output = runtime.block_on(exchange(&query, &address, &request, &body))?;
        let mut stdout = io::stdout().lock();
        writeln!(stdout, "{output}").map_err(Failure::io)?;
        stdout.flush().map_err(Failure::io)
    }

    pub(crate) async fn observe_files(input: FileObservation) -> Result<Value, Failure> {
        let query = match input {
            FileObservation::Read(ref path) => Query::Read(path),
            FileObservation::List(path) => Query::List(path),
            FileObservation::Search(filter) => Query::Search(filter),
        };
        observe(query).await
    }

    pub(crate) async fn observe_memory(action: MemoryAction) -> Result<Value, Failure> {
        observe(Query::Memory(action)).await
    }

    pub(crate) async fn observe_skill(
        operation: project_skill::Operation,
    ) -> Result<Value, Failure> {
        observe(Query::Skill(operation)).await
    }

    pub(crate) async fn observe_edit(input: pane_edit::Request) -> Result<Value, Failure> {
        observe(Query::Edit(input)).await
    }

    pub(crate) async fn observe_git(input: GitObservation) -> Result<Value, Failure> {
        let query = match input {
            GitObservation::Status => Query::GitStatus,
            GitObservation::History => Query::GitHistory,
            GitObservation::CommitDiff(selection) => Query::GitCommitDiff(selection),
            GitObservation::WorktreeDiff(selection) => Query::GitWorktreeDiff(selection),
        };
        observe(query).await
    }

    async fn observe(query: Query<'_>) -> Result<Value, Failure> {
        let (address, request, body) = prepare(&query)?;
        exchange(&query, &address, &request, &body).await
    }

    fn prepare(query: &Query<'_>) -> Result<(SocketAddr, Request, Vec<u8>), Failure> {
        let body = query
            .encode()
            .ok_or_else(|| Failure::input("file request exceeds the request budget"))?;
        let (address, mut request) =
            scope().ok_or_else(|| query.error("current pane environment is invalid"))?;
        request.operation = query.operation();
        Ok((address, request, body))
    }

    async fn exchange(
        query: &Query<'_>,
        address: &SocketAddr,
        request: &Request,
        body: &[u8],
    ) -> Result<Value, Failure> {
        let saving = query.saves();
        let after_send = |message| {
            query.error(if saving {
                Rejection::OutcomeUnknown.code()
            } else {
                message
            })
        };
        use project_transport::TransportError;
        let bytes = project_transport::exchange(
            address,
            request,
            body,
            query.reply_bytes(),
            Instant::now() + project_read::EXCHANGE_TIMEOUT,
        )
        .await
        .map_err(|error| match error {
            TransportError::Before(message) => query.error(message),
            TransportError::After(message) => after_send(message),
            TransportError::WrongOwner => query.error("current pane socket owner does not match"),
            TransportError::Rejected(reason) => query.error(reason.code()),
        })?;
        if let Some(Reply::Rejected(reason)) = Reply::parse(&bytes) {
            return Err(query.error(reason.code()));
        }
        query
            .output(&bytes)
            .ok_or_else(|| {
                after_send(if matches!(query, Query::Memory(_)) {
                    "project memory reply is invalid"
                } else {
                    "project file reply is invalid"
                })
            })?
            .map_err(|reason| query.error(reason))
    }

    #[cfg(test)]
    mod tests;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_cli_uses_one_typed_pane_operation_and_literal_selectors() {
        let list = ["skill", "list", "--kind", "claude"].map(OsString::from);
        let parsed = Query::parse(&list, std::io::empty()).ok().unwrap();
        assert!(matches!(parsed.operation(), Operation::ProjectSkill));
        assert!(matches!(
            project_skill::pane::parse_request(&parsed.encode().unwrap()).unwrap(),
            project_skill::Operation::List(project_skill::Kind::Claude)
        ));
        let catalogue = "10000000-0000-4000-8000-000000000001";
        let item = "10000000-0000-4000-8000-000000000002";
        let read = [
            "skill",
            "read",
            "--catalogue-id",
            catalogue,
            "--item-id",
            item,
            "--path",
            "refs/a.md",
        ];
        let args = read.map(OsString::from);
        let parsed = Query::parse(&args, std::io::empty()).ok().unwrap();
        let project_skill::Operation::Read(selected) =
            project_skill::pane::parse_request(&parsed.encode().unwrap()).unwrap()
        else {
            panic!("expected a selected resource");
        };
        assert_eq!(selected.catalogue_id().to_string(), catalogue);
        assert_eq!(selected.item_id().to_string(), item);
        assert_eq!(selected.path().as_ref().unwrap().as_str(), "refs/a.md");

        for bad in [
            vec!["skill", "list", "--kind", "other"],
            vec!["skill", "read", "--catalogue-id", catalogue],
            vec![
                "skill",
                "read",
                "--catalogue-id",
                catalogue,
                "--item-id",
                item,
                "--path",
                "../escape",
            ],
            vec![
                "skill",
                "read",
                "--catalogue-id",
                catalogue,
                "--item-id",
                item,
                "--item-id",
                item,
            ],
        ] {
            let args: Vec<_> = bad.into_iter().map(OsString::from).collect();
            assert_eq!(Query::parse(&args, std::io::empty()).err().unwrap().code, 2);
        }
    }

    use sodashitsu_workspace_files::git_worktree::{Changes, WorktreeDiff};

    #[test]
    fn git_status_uses_the_fixed_query_and_one_validated_json_result() {
        struct UnusedStdin;
        impl Read for UnusedStdin {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                panic!("git status must not read stdin")
            }
        }

        let args = ["git", "status"].map(OsString::from);
        let query = Query::parse(&args, UnusedStdin).ok().unwrap();
        assert!(matches!(query.operation(), Operation::ProjectGitStatus));
        assert_eq!(query.encode().as_deref(), Some(pane_git_status::REQUEST));
        assert!(!query.saves());
        let changes = Changes::parse(b" M notes.md\0", None).unwrap();
        let line = pane_git_status::encode_reply(&changes).unwrap();
        assert_eq!(query.output(&line), Some(Ok(changes.to_value())));
        assert_eq!(query.output(b"{}\n"), None);

        for args in [
            ["git", "status", "--help"],
            ["git", "status", "src"],
            ["git", "diff", "--cached"],
        ] {
            let args = args.map(OsString::from);
            assert_eq!(Query::parse(&args, UnusedStdin).err().unwrap().code, 2);
        }
    }
    #[test]
    fn git_history_sends_a_fixed_request_and_does_not_read_stdin() {
        use sodashitsu_protocol::git_history::History;

        struct UnusedStdin;
        impl Read for UnusedStdin {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                panic!("git history must not read stdin")
            }
        }
        let args = ["git", "history"].map(OsString::from);
        let query = Query::parse(&args, UnusedStdin).ok().unwrap();
        assert!(matches!(query.operation(), Operation::ProjectGitHistory));
        assert_eq!(query.encode().as_deref(), Some(pane_git_history::REQUEST));
        assert!(!query.saves());
        let complete = serde_json::json!({
            "status":"history",
            "commits":[{
                "id":"1".repeat(40),"parents":["2".repeat(40)],
                "subject":"修正","decorations":"refs/tags/reviewed",
            }],
            "truncated":false,
        });
        for history in [
            History::parse(b"").unwrap(),
            History::NotRepository,
            History::from_value(&complete).unwrap(),
        ] {
            let line = pane_git_history::encode_reply(&history).unwrap();
            assert_eq!(query.output(&line), Some(Ok(history.to_value())));
        }
        assert_eq!(query.output(b"{}\n"), None);
        let error = query.error("invalid response");
        assert_eq!(error.name, "ProjectGitHistoryError");
        assert_eq!(error.code, 1);
        for option in ["HEAD", "--path", "--limit", "--help"] {
            let args = ["git", "history", option].map(OsString::from);
            assert_eq!(Query::parse(&args, UnusedStdin).err().unwrap().code, 2);
        }
    }

    #[test]
    fn git_diff_validates_options_and_emits_the_selected_comparison() {
        for (options, mode, path) in [
            (vec![], "unstaged", None),
            (
                vec!["--path", "notes.md", "--staged"],
                "staged",
                Some("notes.md"),
            ),
            (vec!["--path=--staged"], "unstaged", Some("--staged")),
        ] {
            let mut args = vec![OsString::from("git"), OsString::from("diff")];
            args.extend(options.iter().map(OsString::from));
            let query = Query::parse(&args, std::io::empty()).ok().unwrap();
            assert!(matches!(
                query.operation(),
                Operation::ProjectGitWorktreeDiff
            ));
            let encoded = query.encode().unwrap();
            let selection = pane_git_worktree_diff::parse_request(&encoded).unwrap();
            let result = selection
                .encode_reply(&WorktreeDiff::NotRepository)
                .unwrap();
            let output = query.output(&result).unwrap().unwrap();
            assert_eq!(output["status"], "not_repository");
            assert_eq!(output["patch"], "");
            assert_eq!(output["mode"], mode);
            assert_eq!(output["path"], serde_json::json!(path));
        }
        for options in [
            vec!["--path"],
            vec!["--path", "../outside"],
            vec!["--path="],
            vec!["--path=../outside"],
            vec!["--path", "first", "--path", "second"],
            vec!["--path", "first", "--path=second"],
            vec!["--path=first", "--path", "second"],
            vec!["--staged", "--staged"],
            vec!["--no-index"],
        ] {
            let mut args = vec![OsString::from("git"), OsString::from("diff")];
            args.extend(options.iter().map(OsString::from));
            assert_eq!(Query::parse(&args, std::io::empty()).err().unwrap().code, 2);
        }
    }

    #[test]
    fn git_show_validates_the_commit_path_and_one_result() {
        use sodashitsu_protocol::git_diff::CommitDiff;
        struct UnusedStdin;
        impl Read for UnusedStdin {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                panic!("git show must not read stdin")
            }
        }
        let oid = "1".repeat(40);
        for (options, path) in [
            (vec![], None),
            (vec!["--path", "src/lib.rs"], Some("src/lib.rs")),
            (vec!["--path=--staged"], Some("--staged")),
        ] {
            let mut args = vec!["git", "show", &oid];
            args.extend(options);
            let args: Vec<_> = args.into_iter().map(OsString::from).collect();
            let query = Query::parse(&args, UnusedStdin).ok().unwrap();
            assert!(matches!(query.operation(), Operation::ProjectGitCommitDiff));
            let line = query.encode().unwrap();
            let selection = pane_git_commit_diff::parse_request(&line).unwrap();
            let reply = selection.encode_reply(&CommitDiff::CommitNotFound).unwrap();
            assert_eq!(
                query.output(&reply),
                Some(Ok(serde_json::json!({
                    "status":"commit_not_found","patch":"","commit_id":oid,"path":path,
                })))
            );
            assert_eq!(query.output(b"{}\n"), None);
            let error = query.error("invalid response");
            assert_eq!(error.name, "ProjectGitCommitDiffError");
            assert_eq!(error.code, 1);
        }
        for args in [
            vec!["git", "show"],
            vec!["git", "show", "HEAD"],
            vec!["git", "show", &oid, "--staged"],
            vec!["git", "show", &oid, "--path", "--staged"],
            vec!["git", "show", &oid, "--path", "../out"],
            vec!["git", "show", &oid, "--path=one", "--path", "two"],
        ] {
            let args: Vec<_> = args.into_iter().map(OsString::from).collect();
            assert_eq!(Query::parse(&args, UnusedStdin).err().unwrap().code, 2);
        }
    }

    #[test]
    fn git_diff_rejects_an_option_in_place_of_the_path() {
        for option in ["--staged", "--path", "--no-index", "-name"] {
            let args = ["git", "diff", "--path", option].map(OsString::from);
            assert_eq!(Query::parse(&args, std::io::empty()).err().unwrap().code, 2);
        }
    }
}
