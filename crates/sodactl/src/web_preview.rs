//! Manage preview candidates in the current native pane.
use super::Failure;
use std::ffi::OsString;

mod gateway;
mod helper;

pub(super) fn matches(args: &[OsString]) -> bool {
    args.first().is_some_and(|arg| arg == "preview")
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    if matches!(args, [_, action, ..] if action == "helper") {
        return helper::run(&args[2..]);
    }
    #[cfg(target_os = "linux")]
    return linux::run(&args[1..]);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = args;
        Err(Failure::input("current pane preview requires Linux"))
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{Failure, OsString};
    use crate::pane_invocation::linux::{call_preview, call_preview_open, scope};
    use serde_json::Value;
    use sodashitsu_protocol::{
        pane_invocation::{Operation, parse_id},
        web_preview::{Command, Name, Registration, Selection, pane_open},
    };
    use std::{
        io::{self, Write},
        num::NonZeroU16,
        time::{Duration, Instant},
    };
    use uuid::Uuid;

    const DEADLINE: Duration = Duration::from_secs(3);
    const OPEN_DEADLINE: Duration = Duration::from_secs(30);

    enum OperationArgs {
        Command(Command),
        Stop(Uuid),
        Remove(Uuid),
        Open {
            app: Option<String>,
            viewer: Option<String>,
        },
    }

    fn usage() -> Failure {
        Failure::input(
            "expected sodactl preview register --name NAME --port PORT [--replace], list, viewers, stop ID, remove ID or open [APP] [--viewer VIEWER]",
        )
    }

    fn register(args: &[OsString]) -> Result<Registration, Failure> {
        let mut name = None;
        let mut port = None;
        let mut replace = false;
        let mut flags = args.iter();
        while let Some(flag) = flags.next() {
            match flag.to_str().ok_or_else(usage)? {
                "--name" if name.is_none() => {
                    name = Some(
                        flags
                            .next()
                            .and_then(|value| Name::parse(value.to_str()?))
                            .ok_or_else(usage)?,
                    );
                }
                "--port" if port.is_none() => {
                    port = Some(
                        flags
                            .next()
                            .and_then(|value| value.to_str()?.parse::<NonZeroU16>().ok())
                            .ok_or_else(usage)?,
                    );
                }
                "--replace" if !replace => replace = true,
                _ => return Err(usage()),
            }
        }
        Ok(Registration {
            name: name.ok_or_else(usage)?,
            port: port.ok_or_else(usage)?,
            replace,
        })
    }

    fn parse(args: &[OsString]) -> Result<OperationArgs, Failure> {
        match args {
            [action] if action == "list" => Ok(OperationArgs::Command(Command::List)),
            [action] if action == "viewers" => Ok(OperationArgs::Command(Command::Viewers)),
            [action, id] if action == "stop" || action == "remove" => {
                let id = id.to_str().and_then(parse_id).ok_or_else(usage)?;
                Ok(if action == "stop" {
                    OperationArgs::Stop(id)
                } else {
                    OperationArgs::Remove(id)
                })
            }
            [action, flags @ ..] if action == "register" => {
                Ok(OperationArgs::Command(Command::Register(register(flags)?)))
            }
            [action, flags @ ..] if action == "open" => parse_open(flags),
            _ => Err(usage()),
        }
    }

    fn reference(raw: &OsString) -> Result<String, Failure> {
        let value = raw.to_str().ok_or_else(usage)?;
        let valid_prefix = (4..36).contains(&value.len())
            && value.bytes().enumerate().all(|(index, byte)| {
                if matches!(index, 8 | 13 | 18 | 23) {
                    byte == b'-'
                } else {
                    byte.is_ascii_digit() || matches!(byte, b'a'..=b'f')
                }
            });
        if valid_prefix || parse_id(value).is_some() {
            return Ok(value.to_owned());
        }
        Err(usage())
    }

    fn parse_open(flags: &[OsString]) -> Result<OperationArgs, Failure> {
        let mut app = None;
        let mut viewer = None;
        let mut flags = flags.iter();
        while let Some(arg) = flags.next() {
            if arg == "--viewer" && viewer.is_none() {
                viewer = Some(reference(flags.next().ok_or_else(usage)?)?);
            } else if app.is_none() {
                app = Some(reference(arg)?);
            } else {
                return Err(usage());
            }
        }
        Ok(OperationArgs::Open { app, viewer })
    }

    fn resolution_error(message: &'static str) -> Failure {
        Failure {
            name: "PreviewError",
            message: message.into(),
            code: 1,
        }
    }

    fn resolve(
        list: &Value,
        key: &str,
        reference: Option<&str>,
        ambiguous: &'static str,
    ) -> Result<Uuid, Failure> {
        let items = list[key]
            .as_array()
            .ok_or_else(|| resolution_error("current pane preview reply is invalid"))?;
        let mut selected = None;
        for item in items {
            let text = item["id"]
                .as_str()
                .ok_or_else(|| resolution_error("current pane preview reply is invalid"))?;
            let id = parse_id(text)
                .ok_or_else(|| resolution_error("current pane preview reply is invalid"))?;
            if reference.is_none_or(|prefix| text.starts_with(prefix))
                && selected.replace(id).is_some()
            {
                return Err(resolution_error(ambiguous));
            }
        }
        selected.ok_or_else(|| resolution_error("preview_not_found"))
    }

    fn selected(listed: &Value, id: Uuid) -> Result<Selection, Failure> {
        let mut matching = listed["apps"]
            .as_array()
            .ok_or_else(|| Failure::input("current pane preview reply is invalid"))?
            .iter()
            .filter(|app| app["id"].as_str().and_then(parse_id) == Some(id));
        let app = matching
            .next()
            .ok_or_else(|| Failure::input("preview_not_found"))?;
        if matching.next().is_some() {
            return Err(Failure::input("current pane preview reply is invalid"));
        }
        let expected_generation = app["generation"]
            .as_str()
            .and_then(parse_id)
            .ok_or_else(|| Failure::input("current pane preview reply is invalid"))?;
        Ok(Selection {
            id,
            expected_generation,
        })
    }

    pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
        let operation = parse(args)?;
        let opening = matches!(operation, OperationArgs::Open { .. });
        let (address, mut request) = scope().ok_or_else(|| {
            if opening {
                resolution_error("current pane environment is invalid")
            } else {
                Failure::input("current pane environment is invalid")
            }
        })?;
        let duration = if opening { OPEN_DEADLINE } else { DEADLINE };
        let deadline = Instant::now() + duration;
        let mut send = |command| {
            request.operation = Operation::Preview(command);
            call_preview(&address, &request, deadline)
        };
        let result = match operation {
            OperationArgs::Command(command) => send(command)?,
            OperationArgs::Stop(id) => {
                let list = send(Command::List)?;
                send(Command::Stop(selected(&list, id)?))?
            }
            OperationArgs::Remove(id) => {
                let list = send(Command::List)?;
                send(Command::Remove(selected(&list, id)?))?
            }
            OperationArgs::Open { app, viewer } => {
                let list = send(Command::List)?;
                let id = resolve(&list, "apps", app.as_deref(), "preview_app_required")?;
                let app = selected(&list, id)
                    .map_err(|_| resolution_error("current pane preview reply is invalid"))?;
                let viewer_id = viewer
                    .as_deref()
                    .map(|selected| {
                        let list = send(Command::Viewers)?;
                        resolve(&list, "viewers", Some(selected), "preview_viewer_required")
                    })
                    .transpose()?;
                request.operation = Operation::PreviewOpen(pane_open::Request { app, viewer_id });
                call_preview_open(&address, &request, deadline)?.value()
            }
        };
        let mut out = io::stdout().lock();
        writeln!(out, "{result}").map_err(Failure::io)?;
        out.flush().map_err(Failure::io)
    }
}
