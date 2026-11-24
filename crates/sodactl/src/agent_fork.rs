//! Normal management CLI for a fork of the selected current conversation.
use crate::{Failure, client, graph_reads::IdSelector};
use reqwest::Url;
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

mod flow;

const USAGE: &str = "Usage: sodactl agent fork TARGET --url URL [--worktree BRANCH] [--ca-file ABS] [--no-wait] [--timeout MS] [--json]";
const DEFAULT_WAIT: Duration = Duration::from_secs(11 * 60);

struct Options {
    selector: IdSelector,
    url: Url,
    ca_file: Option<PathBuf>,
    worktree: Option<String>,
    wait: Option<Duration>,
    json: bool,
}

impl Options {
    fn parse(args: &[OsString]) -> Result<Self, Failure> {
        let usage = || Failure::input(USAGE);
        let mut selector = None;
        let mut url = None;
        let mut ca = None;
        let mut worktree = None;
        let mut timeout = None;
        let mut no_wait = false;
        let mut json = false;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--no-wait") if !no_wait => no_wait = true,
                Some("--json") if !json => json = true,
                Some("--worktree") if worktree.is_none() => {
                    let branch = args
                        .next()
                        .and_then(|value| value.to_str())
                        .filter(|value| {
                            sodashitsu_management_client::agent_fork::worktree::valid_branch(value)
                        })
                        .ok_or_else(|| Failure::input("--worktree requires a branch name"))?;
                    worktree = Some(branch.to_owned());
                }
                Some("--url") if url.is_none() => {
                    url = Some(
                        args.next()
                            .and_then(|value| value.to_str())
                            .ok_or_else(usage)?,
                    );
                }
                Some("--ca-file") if ca.is_none() => {
                    ca = Some(Path::new(args.next().ok_or_else(usage)?));
                }
                Some("--timeout") if timeout.is_none() => {
                    let raw = args
                        .next()
                        .and_then(|value| value.to_str())
                        .ok_or_else(usage)?;
                    let wait = raw
                        .parse::<u64>()
                        .ok()
                        .filter(|_| raw.bytes().all(|byte| byte.is_ascii_digit()))
                        .map(Duration::from_millis)
                        .filter(|wait| Instant::now().checked_add(*wait).is_some())
                        .ok_or_else(|| {
                            Failure::input("MS must be a non-negative integer in range")
                        })?;
                    timeout = Some(wait);
                }
                Some(raw) if selector.is_none() && !raw.starts_with("--") => {
                    selector = Some(IdSelector::parse(raw).ok_or_else(|| {
                        Failure::input("TARGET must be a canonical UUID or a prefix of at least four characters")
                    })?);
                }
                _ => return Err(usage()),
            }
        }
        let selector = selector.ok_or_else(usage)?;
        let (url, ca_file) = client::server(url.ok_or_else(usage)?, ca)?;
        Ok(Self {
            selector,
            url,
            ca_file,
            worktree,
            wait: (!no_wait).then_some(timeout.unwrap_or(DEFAULT_WAIT)),
            json,
        })
    }
}

pub(super) fn matches(args: &[OsString]) -> bool {
    matches!(args, [group, command, ..] if group == "agent" && command == "fork")
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let mut stdout = io::stdout().lock();
    if matches!(args, [option] if option == "--help") {
        return writeln!(stdout, "{USAGE}").map_err(Failure::io);
    }
    let options = Options::parse(args)?;
    let json = options.json;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| client::network())?;
    let result = runtime.block_on(options.execute())?;
    if json {
        serde_json::to_writer(&mut stdout, &result)
            .map_err(|error| Failure::io(io::Error::other(error)))?;
        writeln!(stdout).map_err(Failure::io)?;
    } else {
        writeln!(
            stdout,
            "fork {}: operation {}, workspace {}, pane {}, run {}",
            result.status,
            result.operation_id,
            result.child.workspace_id,
            result.child.pane_id,
            result.child.run_id,
        )
        .map_err(Failure::io)?;
        if let Some(path) = &result.worktree_path {
            writeln!(stdout, "worktree {path:?}").map_err(Failure::io)?;
        }
    }
    stdout.flush().map_err(Failure::io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn fork_cli_parses_target_and_uses_the_existing_safe_connection_policy() {
        let parse =
            |args: &[&str]| Options::parse(&args.iter().map(OsString::from).collect::<Vec<_>>());
        let url = "http://127.0.0.1:1";
        let options = parse(&["abcd", "--url", url]).unwrap();
        assert_eq!(options.url.as_str(), "http://127.0.0.1:1/");
        assert!(options.ca_file.is_none());
        assert!(options.worktree.is_none());
        assert!(options.selector.matches(Uuid::from_u128(0xabcd << 112)));
        assert_eq!(options.wait, Some(DEFAULT_WAIT));
        assert!(!options.json);
        let options = parse(&["--json", "--url", url, "abcd", "--no-wait"]).unwrap();
        assert_eq!(options.wait, None);
        assert!(options.json);
        assert_eq!(
            parse(&["abcd", "--url", url, "--worktree", "worktree/new"])
                .unwrap()
                .worktree
                .as_deref(),
            Some("worktree/new"),
        );
        assert_eq!(
            parse(&["abcd", "--timeout", "0", "--url", url])
                .unwrap()
                .wait,
            Some(Duration::ZERO)
        );
        for args in [
            vec!["abc", "--url", url],
            vec!["abcd", "--timeout", "3.5", "--url", url],
            vec!["abcd", "--timeout", "+5", "--url", url],
            vec!["abcd", "--session-id", "abcd", "--url", url],
            vec!["abcd", "--no-wait", "--no-wait", "--url", url],
            vec![
                "abcd",
                "--worktree",
                "one",
                "--worktree",
                "two",
                "--url",
                url,
            ],
            vec!["abcd", "--worktree", "--json", "--url", url],
            vec!["abcd", "--url", "http://192.0.2.25"],
            vec!["abcd", "--url", url, "--ca-file", "relative.pem"],
            vec!["abcd", "bcde", "--url", url],
        ] {
            assert!(matches!(parse(&args), Err(Failure { code: 2, .. })));
        }
    }
}
