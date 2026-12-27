//! Normal management CLI for a fork of the selected current conversation.
use crate::{Failure, client, graph_reads::IdSelector};
use reqwest::Url;
use sodashitsu_management_client::agent_fork::{NoticeSkip, NoticeStage};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

mod flow;

const USAGE: &str = "Usage: sodactl agent fork TARGET --url URL [--worktree BRANCH [--first-notice]] [--ca-file ABS] [--no-wait] [--timeout MS] [--json]";
const DEFAULT_WAIT: Duration = Duration::from_secs(11 * 60);

struct Options {
    selector: IdSelector,
    url: Url,
    ca_file: Option<PathBuf>,
    worktree: Option<String>,
    first_notice: bool,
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
        let mut first_notice = false;
        let mut timeout = None;
        let mut no_wait = false;
        let mut no_note = false;
        let mut json = false;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--no-wait") if !no_wait => no_wait = true,
                Some("--no-note") if !no_note => no_note = true,
                Some("--first-notice") if !first_notice => first_notice = true,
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
        if no_note && first_notice {
            return Err(Failure::input(
                "--no-note cannot be combined with --first-notice",
            ));
        }
        if first_notice && (worktree.is_none() || no_wait) {
            return Err(Failure::input(
                "--first-notice requires --worktree and waiting for the result",
            ));
        }
        let selector = selector.ok_or_else(usage)?;
        let default_url = client::default_url();
        let (url, ca_file) = client::server(url.unwrap_or(&default_url), ca)?;
        let wait = timeout.unwrap_or(DEFAULT_WAIT);
        Ok(Self {
            selector,
            url,
            ca_file,
            worktree,
            first_notice,
            wait: (!no_wait).then_some(if first_notice {
                wait.min(DEFAULT_WAIT)
            } else {
                wait
            }),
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
        if let Some(notice) = result.first_notice {
            write!(stdout, "first notice: {}", notice_status(notice.status))
                .map_err(Failure::io)?;
            if let Some(reason) = notice.reason {
                write!(stdout, " ({})", notice_reason(reason)).map_err(Failure::io)?;
            }
            writeln!(stdout).map_err(Failure::io)?;
        }
    }
    stdout.flush().map_err(Failure::io)
}

fn notice_status(status: NoticeStage) -> &'static str {
    match status {
        NoticeStage::Off => "off",
        NoticeStage::Waiting => "waiting for the child terminal",
        NoticeStage::Sent => "sent",
        NoticeStage::Skipped => "skipped",
        NoticeStage::Partial => "partially written",
        NoticeStage::OutcomeUnknown => "write outcome unknown",
        NoticeStage::Unavailable => "status unavailable",
    }
}

fn notice_reason(reason: NoticeSkip) -> &'static str {
    match reason {
        NoticeSkip::UnsafePath => "the worktree or source path could not be included safely",
        NoticeSkip::Capacity => "the notice service is busy",
        NoticeSkip::DetectionTimeout => "The agent was not detected before the deadline",
        NoticeSkip::ReadinessTimeout => "the child input field was not ready before the deadline",
        NoticeSkip::AgentChanged => {
            "the agent changed or input was received before it was identified"
        }
        NoticeSkip::WrongEngine => "a different agent was detected",
        NoticeSkip::ChildChanged => "the child terminal run changed",
        NoticeSkip::AuthorityLost => "the initiating connection or authorization was lost",
        NoticeSkip::ServerStopping => "the server stopped",
        NoticeSkip::NotWritten => "nothing was written to the child terminal",
    }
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
        assert!(!options.first_notice);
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

    #[test]
    fn first_notice_requires_an_explicit_waited_worktree_and_caps_only_the_selected_wait() {
        let parse = |flags: &[&str]| {
            let args = ["abcd", "--url", "http://127.0.0.1:1"]
                .into_iter()
                .chain(flags.iter().copied())
                .map(OsString::from)
                .collect::<Vec<_>>();
            Options::parse(&args)
        };
        for flags in [
            vec!["--first-notice"],
            vec!["--first-notice", "--worktree", "new", "--no-wait"],
            vec!["--first-notice", "--worktree", "new", "--first-notice"],
        ] {
            assert!(matches!(parse(&flags), Err(Failure { code: 2, .. })));
        }
        assert!(!parse(&["--worktree", "new"]).unwrap().first_notice);
        for (ms, selected, expected) in [
            ("0", true, Duration::ZERO),
            ("5000", true, Duration::from_secs(5)),
            ("660001", true, DEFAULT_WAIT),
            ("660001", false, Duration::from_millis(660001)),
        ] {
            let mut flags = vec!["--worktree", "new", "--timeout", ms];
            if selected {
                flags.push("--first-notice");
            }
            let parsed = parse(&flags).unwrap();
            assert_eq!(parsed.first_notice, selected);
            assert_eq!(parsed.wait, Some(expected));
        }
        let defaults = parse(&["--worktree", "new", "--first-notice"]).unwrap();
        assert!(defaults.first_notice);
        assert_eq!(defaults.wait, Some(DEFAULT_WAIT));
    }
}
