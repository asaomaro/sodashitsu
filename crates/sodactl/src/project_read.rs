use crate::Failure;
use sodashitsu_protocol::pane_invocation::{Operation, project_read};
use sodashitsu_workspace_files::{
    RelativePath, SearchMode, operator_search::Filter, pane_listing, pane_search,
};
use std::ffi::OsString;

enum Query<'a> {
    Read(&'a str),
    List(RelativePath),
    Search(Filter),
}

impl<'a> Query<'a> {
    fn parse(args: &'a [OsString]) -> Result<Self, Failure> {
        match args {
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
                "expected sodactl work file read, list, or search",
            )),
        }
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
        }
    }

    fn operation(&self) -> Operation {
        match self {
            Self::Read(_) => Operation::ProjectRead,
            Self::List(_) => Operation::ProjectList,
            Self::Search(_) => Operation::ProjectSearch,
        }
    }

    fn reply_bytes(&self) -> usize {
        match self {
            Self::Search(_) => pane_search::REPLY_LINE_BYTES,
            _ => project_read::REPLY_LINE_BYTES,
        }
    }

    fn output(&self, line: &[u8]) -> Option<serde_json::Value> {
        match self {
            Self::Read(path) => {
                let text = project_read::parse_reply(path, line)?;
                Some(serde_json::json!({"path":path,"text":text}))
            }
            Self::List(path) => serde_json::to_value(pane_listing::parse_reply(path, line)?).ok(),
            Self::Search(filter) => {
                serde_json::to_value(pane_search::parse_reply(filter, line)?).ok()
            }
        }
    }
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let query = Query::parse(args)?;
    #[cfg(target_os = "linux")]
    return linux::run(query);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = query;
        Err(unavailable("current operator pane requires Linux"))
    }
}

fn unavailable(message: &'static str) -> Failure {
    Failure {
        name: "ProjectReadError",
        message: message.into(),
        code: 1,
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{Failure, Query, project_read, unavailable};
    use crate::pane_invocation::linux::scope;
    use sodashitsu_protocol::pane_invocation::{LINE_BYTES, Reply};
    use std::io::{self, Write};
    use tokio::{
        io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
        net::UnixStream,
    };

    pub(super) fn run(query: Query<'_>) -> Result<(), Failure> {
        let body = query
            .encode()
            .ok_or_else(|| Failure::input("path exceeds the request budget"))?;
        let (address, mut request) =
            scope().ok_or_else(|| unavailable("current pane environment is invalid"))?;
        request.operation = query.operation();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| unavailable("project read client could not start"))?;
        let output = runtime.block_on(async {
            tokio::time::timeout(project_read::EXCHANGE_TIMEOUT, async {
                let stream = UnixStream::connect_addr(&address)
                    .await
                    .map_err(|_| unavailable("current pane socket is unavailable"))?;
                if !stream
                    .peer_cred()
                    .is_ok_and(|peer| peer.uid() == nix::unistd::geteuid().as_raw())
                {
                    return Err(unavailable("current pane socket owner does not match"));
                }
                let (read, mut write) = stream.into_split();
                let mut reader = BufReader::new(read);
                write
                    .write_all(&request.encode())
                    .await
                    .map_err(|_| unavailable("project file header could not be sent"))?;
                let mut line = Vec::new();
                (&mut reader)
                    .take(LINE_BYTES as u64 + 1)
                    .read_until(b'\n', &mut line)
                    .await
                    .map_err(|_| unavailable("project file acknowledgement could not be read"))?;
                match Reply::parse(&line) {
                    Some(Reply::Running(target)) if target == request.target => {}
                    Some(Reply::Rejected(reason)) => return Err(unavailable(reason.code())),
                    _ => return Err(unavailable("project file acknowledgement is invalid")),
                }
                write
                    .write_all(&body)
                    .await
                    .map_err(|_| unavailable("project file request could not be sent"))?;
                line.clear();
                reader
                    .take(query.reply_bytes() as u64 + 1)
                    .read_to_end(&mut line)
                    .await
                    .map_err(|_| unavailable("project file reply could not be read"))?;
                if let Some(Reply::Rejected(reason)) = Reply::parse(&line) {
                    return Err(unavailable(reason.code()));
                }
                query
                    .output(&line)
                    .ok_or_else(|| unavailable("project file reply is invalid"))
            })
            .await
            .map_err(|_| unavailable("project file operation timed out"))?
        })?;
        let mut stdout = io::stdout().lock();
        writeln!(stdout, "{output}").map_err(Failure::io)?;
        stdout.flush().map_err(Failure::io)
    }
}
