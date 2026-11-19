//! Linux adapters for the engines' official stdin events.
use super::Failure;
use sodashitsu_protocol::agent_report::Engine;
use std::ffi::OsString;

pub(super) fn matches(args: &[OsString]) -> bool {
    args.first().is_some_and(|arg| arg == "agent")
        && args.get(1).is_some_and(|arg| arg == "report-hook")
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    if args.len() != 4 || args[2] != "--engine" {
        return Err(Failure::input(
            "expected sodactl agent report-hook --engine claude|codex",
        ));
    }
    let engine = args[3]
        .to_str()
        .and_then(Engine::parse)
        .ok_or_else(|| Failure::input("unknown agent hook engine"))?;
    #[cfg(target_os = "linux")]
    linux::report(engine);
    #[cfg(not(target_os = "linux"))]
    let _ = engine;
    Ok(())
}

#[cfg(target_os = "linux")]
mod linux {
    use super::Engine;
    use crate::pane_invocation;
    use nix::{
        errno::Errno,
        poll::{PollFd, PollFlags, PollTimeout, poll},
        unistd::read,
    };
    use sodashitsu_protocol::{
        agent_report::{Event, InputActivity, SessionId, Source},
        json::{Limits, parse},
        pane_invocation::Operation,
        subagent_report::{Event as ChildEvent, Id, Kind},
    };
    use std::{
        fs::{self, File, OpenOptions},
        io,
        os::{
            fd::{AsFd, AsRawFd, BorrowedFd},
            unix::fs::{FileTypeExt, OpenOptionsExt},
        },
        time::{Duration, Instant},
    };

    const INPUT_BYTES: usize = 32 * 1024;
    const STOP_INPUT_BYTES: usize = 128 * 1024;
    const DEADLINE: Duration = Duration::from_millis(500);

    fn nonblocking_pipe(fd: BorrowedFd<'_>) -> Option<File> {
        let path = format!("/proc/self/fd/{}", fd.as_raw_fd());
        if !fs::metadata(&path).ok()?.file_type().is_fifo() {
            return None;
        }
        // Reopening gives this hook its own status flags, even when the input
        // pipe's read end was inherited by a second reader.
        OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NONBLOCK)
            .open(path)
            .ok()
    }

    fn read_input(fd: BorrowedFd<'_>, deadline: Instant, limit: usize) -> Option<Vec<u8>> {
        let mut data = Vec::new();
        let mut buffer = [0; 4096];
        loop {
            let remaining = deadline.checked_duration_since(Instant::now())?;
            let wait = PollTimeout::try_from(remaining).ok()?;
            let mut fds = [PollFd::new(fd, PollFlags::POLLIN)];
            match poll(&mut fds, wait) {
                Ok(0) | Err(Errno::EINTR) => continue,
                Ok(_) => {}
                Err(_) => return None,
            }
            if !fds[0]
                .revents()?
                .intersects(PollFlags::POLLIN | PollFlags::POLLHUP)
                || Instant::now() >= deadline
            {
                return None;
            }
            let take = buffer.len().min(limit + 1 - data.len());
            let n = match read(fd, &mut buffer[..take]) {
                Err(Errno::EINTR | Errno::EAGAIN) => continue,
                Ok(0) => return Some(data),
                Ok(n) => n,
                Err(_) => return None,
            };
            if data.len() + n > limit {
                return None;
            }
            data.extend_from_slice(&buffer[..n]);
        }
    }

    fn parse_hook(input: &[u8], engine: Engine, limit: usize) -> Option<Event> {
        let value = parse(
            input,
            Limits {
                input_bytes: limit,
                output_bytes: limit,
                max_depth: 16,
                max_nodes: 2048,
            },
        )
        .ok()?;
        let object = value.as_object()?;
        let session = SessionId::parse(object.get("session_id")?.as_str()?)?;
        let name = object.get("hook_event_name")?.as_str()?;
        // Claude includes the child's final message in SubagentStop. Only
        // that event can qualify for the larger input limit.
        if input.len() > INPUT_BYTES && name != "SubagentStop" {
            return None;
        }
        match name {
            "SessionStart" => Some(Event::Start {
                engine,
                session,
                source: Source::parse(object.get("source")?.as_str()?)?,
            }),
            "SessionEnd" => Some(Event::End { engine, session }),
            "Notification"
                if engine == Engine::Claude
                    && object.get("notification_type")?.as_str()? == "idle_prompt" =>
            {
                Some(Event::InputActivity {
                    engine,
                    session,
                    state: InputActivity::Waiting,
                })
            }
            "UserPromptSubmit" => Some(Event::InputActivity {
                engine,
                session,
                state: InputActivity::Resumed,
            }),
            "SubagentStart" | "SubagentStop" if engine == Engine::Claude => {
                let id = Id::parse(object.get("agent_id")?.as_str()?)?;
                let event = if name == "SubagentStart" {
                    ChildEvent::Start {
                        id,
                        kind: Kind::parse(object.get("agent_type")?.as_str()?)?,
                    }
                } else {
                    ChildEvent::Stop { id }
                };
                Some(Event::Subagent { session, event })
            }
            _ => None,
        }
    }

    pub(super) fn report(engine: Engine) {
        let deadline = Instant::now() + DEADLINE;
        let Some((address, mut request)) = pane_invocation::linux::scope() else {
            return;
        };
        let Some(input) = nonblocking_pipe(io::stdin().as_fd()) else {
            return;
        };
        let limit = match engine {
            Engine::Claude => STOP_INPUT_BYTES,
            Engine::Codex => INPUT_BYTES,
        };
        let Some(event) = read_input(input.as_fd(), deadline, limit)
            .and_then(|input| parse_hook(&input, engine, limit))
        else {
            return;
        };
        request.operation = Operation::AgentReport(event);
        let _ = pane_invocation::linux::call(&address, &request, deadline);
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use nix::unistd::{pipe, write};

        fn nonblocking(fd: BorrowedFd<'_>) -> bool {
            let info = fs::read_to_string(format!("/proc/self/fdinfo/{}", fd.as_raw_fd())).unwrap();
            let flags = info
                .lines()
                .find_map(|line| line.strip_prefix("flags:"))
                .unwrap();
            u32::from_str_radix(flags.trim(), 8).unwrap() & nix::libc::O_NONBLOCK as u32 != 0
        }

        #[test]
        fn official_input_activity_keeps_only_the_engine_and_session() {
            use sodashitsu_protocol::pane_invocation::{Capability, Request, Target};
            let notification = serde_json::json!({
                "hook_event_name":"Notification", "session_id":"agent_session",
                "notification_type":"idle_prompt", "message":"private message",
                "cwd":"/tmp/private-project", "transcript_path":"/tmp/private-transcript",
            });
            let encode = |value: &serde_json::Value, engine| {
                parse_hook(
                    &serde_json::to_vec(value).unwrap(),
                    engine,
                    STOP_INPUT_BYTES,
                )
            };
            let event = encode(&notification, Engine::Claude).unwrap();
            assert!(
                matches!(event, Event::InputActivity { engine: Engine::Claude, state: InputActivity::Waiting, ref session } if session.as_str() == "agent_session")
            );
            let mut request = Request::status(
                Target {
                    pane_id: uuid::Uuid::from_u128(1),
                    run_id: uuid::Uuid::from_u128(2),
                },
                Capability::new([0x17; sodashitsu_protocol::pane_invocation::CAPABILITY_BYTES]),
            );
            request.operation = Operation::AgentReport(event);
            let wire = String::from_utf8(request.encode()).unwrap();
            for private in ["private message", "private-project", "private-transcript"] {
                assert!(!wire.contains(private));
            }
            assert!(encode(&notification, Engine::Codex).is_none());
            for invalid in [
                serde_json::json!("permission_prompt"),
                serde_json::json!("auth_success"),
                serde_json::Value::Null,
            ] {
                let mut altered = notification.clone();
                altered["notification_type"] = invalid;
                assert!(encode(&altered, Engine::Claude).is_none());
            }
            let mut submission = serde_json::json!({
                "hook_event_name":"UserPromptSubmit","session_id":"agent_session",
                "prompt":"private prompt",
            });
            for engine in [Engine::Claude, Engine::Codex] {
                let event = encode(&submission, engine).unwrap();
                assert!(
                    matches!(event, Event::InputActivity { engine: actual, state: InputActivity::Resumed, .. } if actual == engine)
                );
                request.operation = Operation::AgentReport(event);
                assert!(
                    !String::from_utf8(request.encode())
                        .unwrap()
                        .contains("private prompt")
                );
            }
            submission["prompt"] = serde_json::Value::String("x".repeat(INPUT_BYTES));
            assert!(encode(&submission, Engine::Claude).is_none());
            assert!(
                encode(
                    &serde_json::json!({"hook_event_name":"Stop","session_id":"agent_session"}),
                    Engine::Claude
                )
                .is_none()
            );
        }

        #[test]
        fn reopened_input_stays_nonblocking_after_a_shared_reader_drains_the_pipe() {
            let (original, writer) = pipe().unwrap();
            let owned = nonblocking_pipe(original.as_fd()).unwrap();
            assert!(nonblocking(owned.as_fd()));
            assert!(!nonblocking(original.as_fd()));
            write(&writer, b"{").unwrap();
            let mut buffer = [0];
            assert_eq!(read(&original, &mut buffer), Ok(1));
            assert_eq!(read(&owned, &mut buffer), Err(Errno::EAGAIN));
            drop(writer);
            assert_eq!(read(&owned, &mut buffer), Ok(0));
        }
    }
}
