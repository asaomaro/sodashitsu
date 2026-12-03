use super::Failure;
use std::ffi::OsString;

const USAGE: &str = "Usage: sodactl display --features | list | close [--] NAME | close --all\n       sodactl display send NAME [--json JSON]\n       sodactl display wait [--after CURSOR] [--timeout-ms N] [--] [NAME]\n       sodactl display events [--after CURSOR] [--] [NAME ...]\n       sodactl display set NAME [--kind panel|band] [--format text|markdown|html|script-html]\n                           [--text TEXT | --file PATH] [--title TITLE] [--dock right|left|top|bottom|float] [--edge top|bottom] [--size N] [--ttl-ms N] [--collapsed] [--wait [--timeout-ms N]]";

#[cfg(target_os = "linux")]
#[path = "pane_display/events.rs"]
mod events;

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    if matches!(args, [option] if option == "--help" || option == "-h") {
        use std::io::{self, Write};
        return writeln!(io::stdout().lock(), "{USAGE}").map_err(Failure::io);
    }
    #[cfg(target_os = "linux")]
    return linux::run(args);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = args;
        Err(Failure {
            name: "DisplayError",
            message: "current-pane display is unavailable on this platform".into(),
            code: 1,
        })
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{Failure, USAGE, events};
    use crate::pane_invocation::linux::scope;
    use serde_json::{Map, Value, json};
    use sodashitsu_display::{Command, Data, Name, limits};
    use sodashitsu_protocol::pane_invocation::{
        self, LINE_BYTES, Reply, Request,
        display::{self, Operation, Version},
    };
    use std::{
        ffi::{OsStr, OsString},
        fs::OpenOptions,
        io::{self, IsTerminal, Read, Write},
        os::unix::fs::OpenOptionsExt,
        time::Duration,
    };
    use tokio::{
        io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
        net::{UnixStream, unix::SocketAddr},
    };

    pub(super) fn failure(message: &str) -> Failure {
        Failure {
            name: "DisplayError",
            message: message.into(),
            code: 1,
        }
    }

    pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
        let [command, tail @ ..] = args else {
            return Err(Failure::input(USAGE));
        };
        let command = utf8(command)?;
        let operation = match (command, tail) {
            ("--features", []) => Operation::Features,
            ("list", []) => Operation::List,
            ("close", [_]) => Operation::Close,
            ("close", [separator, _]) if separator == "--" => Operation::Close,
            ("set", [_, ..]) => Operation::Set,
            ("send", [_, ..]) => Operation::Send,
            ("wait" | "events", _) => Operation::Wait,
            _ => return Err(Failure::input(USAGE)),
        };
        let (address, request) =
            scope().ok_or_else(|| failure("a running local pane is required"))?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(Failure::io)?;
        let mut client = Client { address, request };
        if operation == Operation::Wait {
            return runtime.block_on(events::run(&mut client, command == "events", tail));
        }
        let (body, wait) = match operation {
            Operation::Features | Operation::List => (None, None),
            Operation::Close => {
                let params = match tail {
                    [flag] if flag == "--all" => json!({"all": true}),
                    [name] | [_, name] => json!({"name": utf8(name)?}),
                    _ => return Err(Failure::input(USAGE)),
                };
                (Some(params), None)
            }
            Operation::Set => {
                let (params, wait) = set_params(tail)?;
                (Some(params), wait)
            }
            Operation::Send => return runtime.block_on(send(&mut client, tail)),
            Operation::Wait => unreachable!("handled"),
        };
        let body = body
            .map(|mut body| {
                body.as_object_mut()
                    .expect("display parameters")
                    .insert("paneId".into(), json!(client.request.target.pane_id));
                Command::from_value(operation.header(), Some(&body))
                    .map_err(|error| Failure::input(error.to_string()))?;
                body.as_object_mut()
                    .expect("display parameters")
                    .remove("paneId");
                encode_body(&body, limits::REQUEST_BYTES)
            })
            .transpose()?;
        runtime.block_on(async {
            let result = client
                .call(operation, body.as_deref(), Duration::from_secs(5))
                .await?;
            if let Some(timeout_ms) = wait {
                events::after_set(&mut client, &result, timeout_ms).await
            } else {
                print(&result)
            }
        })
    }

    pub(super) struct Client {
        address: SocketAddr,
        request: Request,
    }

    impl Client {
        pub(super) fn pane(&self) -> uuid::Uuid {
            self.request.target.pane_id
        }

        pub(super) async fn call(
            &mut self,
            operation: Operation,
            body: Option<&[u8]>,
            budget: Duration,
        ) -> Result<Value, Failure> {
            self.request.operation = pane_invocation::Operation::Display(operation);
            exchange(
                &self.address,
                &self.request,
                body,
                budget,
                matches!(
                    operation,
                    Operation::Set | Operation::Close | Operation::Send
                ),
            )
            .await
        }
    }

    pub(super) fn print(value: &Value) -> Result<(), Failure> {
        let mut stdout = io::stdout().lock();
        writeln!(stdout, "{value}")
            .and_then(|()| stdout.flush())
            .map_err(|error| {
                if error.kind() == io::ErrorKind::BrokenPipe {
                    Failure {
                        name: "DisplayOutputClosed",
                        message: "display output is closed".into(),
                        code: 1,
                    }
                } else {
                    Failure::io(error)
                }
            })
    }

    fn encode_body(value: &Value, limit: usize) -> Result<Vec<u8>, Failure> {
        let mut encoded = value.to_string().into_bytes();
        encoded.push(b'\n');
        if encoded.len() > limit {
            return Err(Failure::input(
                "encoded display request exceeds its size limit",
            ));
        }
        Ok(encoded)
    }

    async fn send(client: &mut Client, args: &[OsString]) -> Result<(), Failure> {
        let name =
            Name::parse(utf8(&args[0])?).map_err(|error| Failure::input(error.to_string()))?;
        let raw = match &args[1..] {
            [] => read_stdin(limits::SEND_BYTES)?,
            [flag, text] if flag == "--json" => utf8(text)?.as_bytes().to_vec(),
            _ => return Err(Failure::input(USAGE)),
        };
        let value = sodashitsu_protocol::json::parse(
            &raw,
            sodashitsu_protocol::json::Limits {
                input_bytes: limits::SEND_BYTES,
                output_bytes: limits::SEND_BYTES,
                max_depth: limits::DATA_DEPTH,
                max_nodes: limits::DATA_NODES,
            },
        )
        .map_err(|_| Failure::input("display data must be bounded JSON with unique object keys"))?;
        let data = Data::from_value(&value).map_err(|error| Failure::input(error.to_string()))?;
        let budget = Duration::from_secs(5);
        let list = client.call(Operation::List, None, budget).await?;
        let selected = list["displays"]
            .as_array()
            .ok_or_else(|| failure("invalid display list"))?
            .iter()
            .find(|item| item["name"].as_str() == Some(name.as_str()));
        let Some(selected) = selected else {
            let features = client.call(Operation::Features, None, budget).await?;
            return Err(failure(
                if features["scriptEnabled"] == Value::Bool(false) {
                    "unauthorized"
                } else {
                    "not_found"
                },
            ));
        };
        let version = version_from(selected)?;
        let body = encode_body(
            &json!({
                "name": name, "id": version.id, "version": version.version, "data": data.value(),
            }),
            display::SEND_LINE_BYTES,
        )?;
        print(&client.call(Operation::Send, Some(&body), budget).await?)
    }

    pub(super) fn version_from(value: &Value) -> Result<Version, Failure> {
        let id = |key| {
            value[key]
                .as_str()
                .and_then(pane_invocation::parse_id)
                .ok_or_else(|| failure("invalid display version receipt"))
        };
        Ok(Version {
            id: id("id")?,
            version: id("version")?,
        })
    }

    pub(super) fn utf8(arg: &OsStr) -> Result<&str, Failure> {
        arg.to_str()
            .ok_or_else(|| Failure::input("display arguments must be UTF-8"))
    }

    fn set_params(args: &[OsString]) -> Result<(Value, Option<u64>), Failure> {
        let mut params = Map::new();
        params.insert("name".into(), json!(utf8(&args[0])?));
        let mut source = None;
        let mut wait = false;
        let mut timeout = None;
        let mut options = args[1..].iter();
        while let Some(option) = options.next() {
            let option = utf8(option)?;
            if option == "--wait" {
                if wait {
                    return Err(Failure::input("duplicate --wait"));
                }
                wait = true;
                continue;
            }
            if option == "--collapsed" {
                if params
                    .insert("collapsed".into(), Value::Bool(true))
                    .is_some()
                {
                    return Err(Failure::input("duplicate --collapsed"));
                }
                continue;
            }
            let arg = options.next().ok_or_else(|| Failure::input(USAGE))?;
            let (key, value) = match option {
                "--text" | "--file" => {
                    if source.replace((option, arg.as_os_str())).is_some() {
                        return Err(Failure::input("choose one display content source"));
                    }
                    continue;
                }
                "--kind" => ("kind", json!(utf8(arg)?)),
                "--format" => ("format", json!(utf8(arg)?)),
                "--title" => ("title", json!(utf8(arg)?)),
                "--dock" => ("dock", json!(utf8(arg)?)),
                "--edge" => ("edge", json!(utf8(arg)?)),
                "--size" => ("size", json!(unsigned(arg)?)),
                "--ttl-ms" => ("ttlMs", json!(unsigned(arg)?)),
                "--timeout-ms" => {
                    if timeout.replace(events::wait_timeout(arg)?).is_some() {
                        return Err(Failure::input("duplicate --timeout-ms"));
                    }
                    continue;
                }
                _ => return Err(Failure::input(USAGE)),
            };
            if params.insert(key.into(), value).is_some() {
                return Err(Failure::input(format!("duplicate {option}")));
            }
        }
        params.entry("kind").or_insert_with(|| json!("panel"));
        params.entry("format").or_insert_with(|| json!("text"));
        let kind = params["kind"].as_str().unwrap_or("");
        if !matches!(kind, "panel" | "band")
            || params.get("dock").is_some_and(|v| {
                kind != "panel"
                    || !matches!(
                        v.as_str(),
                        Some("right" | "left" | "top" | "bottom" | "float")
                    )
            })
            || params
                .get("edge")
                .is_some_and(|v| kind != "band" || !matches!(v.as_str(), Some("top" | "bottom")))
        {
            return Err(Failure::input("invalid display kind or placement"));
        }
        params.insert("content".into(), json!(content(source)?));
        if timeout.is_some() && !wait {
            return Err(Failure::input("--timeout-ms requires --wait"));
        }
        Ok((
            Value::Object(params),
            wait.then(|| timeout.unwrap_or(display::WAIT_DEFAULT_MS)),
        ))
    }

    pub(super) fn unsigned(arg: &OsStr) -> Result<u64, Failure> {
        let arg = utf8(arg)?;
        if arg.is_empty() || !arg.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(Failure::input("expected an unsigned integer"));
        }
        arg.parse()
            .map_err(|_| Failure::input("unsigned integer is out of range"))
    }

    fn content(source: Option<(&str, &OsStr)>) -> Result<String, Failure> {
        match source {
            Some(("--text", text)) => Ok(utf8(text)?.to_owned()),
            Some(("--file", path)) if path != "-" => {
                let file = OpenOptions::new()
                    .read(true)
                    .custom_flags(nix::libc::O_NONBLOCK)
                    .open(path)
                    .map_err(|_| Failure::input("cannot open display content file"))?;
                if !file.metadata().map_err(Failure::io)?.is_file() {
                    return Err(Failure::input("display content must be a regular file"));
                }
                read_content(file)
            }
            _ => String::from_utf8(read_stdin(limits::CONTENT_BYTES)?)
                .map_err(|_| Failure::input("display content must be UTF-8")),
        }
    }

    fn read_stdin(limit: usize) -> Result<Vec<u8>, Failure> {
        let stdin = io::stdin().lock();
        if stdin.is_terminal() {
            return Err(Failure::input(
                "pipe display input to stdin or pass an explicit value",
            ));
        }
        let mut bytes = Vec::new();
        stdin
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(Failure::io)?;
        if bytes.len() > limit {
            return Err(Failure::input("display input exceeds its size limit"));
        }
        Ok(bytes)
    }

    fn read_content(reader: impl Read) -> Result<String, Failure> {
        let mut bytes = Vec::new();
        reader
            .take(limits::CONTENT_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(Failure::io)?;
        if bytes.len() > limits::CONTENT_BYTES {
            return Err(Failure::input("display content exceeds 2 MiB"));
        }
        String::from_utf8(bytes).map_err(|_| Failure::input("display content must be UTF-8"))
    }

    #[cfg(test)]
    mod placement_tests {
        use super::*;
        fn args(values: &[&str]) -> Vec<OsString> {
            values.iter().map(OsString::from).collect()
        }
        #[test]
        fn placement_is_validated_before_content_file_is_opened() {
            for values in [
                vec!["x", "--dock", "center"],
                vec!["x", "--edge", "top"],
                vec!["x", "--kind", "band", "--dock", "left"],
                vec!["x", "--dock", "left", "--dock", "right"],
            ] {
                let mut input = args(&values);
                input.extend(args(&["--file", "/definitely-not-a-display-file"]));
                let error = set_params(&input).unwrap_err();
                assert_ne!(error.message, "cannot open display content file");
            }
            let (panel, _) = set_params(&args(&["x", "--dock", "left", "--text", "ok"])).unwrap();
            assert_eq!(panel["dock"], "left");
            let (band, _) = set_params(&args(&[
                "x", "--kind", "band", "--edge", "bottom", "--text", "ok",
            ]))
            .unwrap();
            assert_eq!(band["edge"], "bottom");
        }
    }

    async fn exchange(
        address: &SocketAddr,
        request: &Request,
        body: Option<&[u8]>,
        budget: Duration,
        effect: bool,
    ) -> Result<Value, Failure> {
        let timeout = Duration::from_secs(3);
        let (mut reader, mut write) = tokio::time::timeout(timeout, async {
            let stream = UnixStream::connect_addr(address)
                .await
                .map_err(|_| failure("current pane socket is unavailable"))?;
            if !stream
                .peer_cred()
                .is_ok_and(|peer| peer.uid() == nix::unistd::geteuid().as_raw())
            {
                return Err(failure("current pane socket owner does not match"));
            }
            let (read, mut write) = stream.into_split();
            let mut reader = BufReader::new(read);
            write
                .write_all(&request.encode())
                .await
                .map_err(|_| failure("could not send display header"))?;
            if body.is_some() {
                let mut line = Vec::new();
                (&mut reader)
                    .take(LINE_BYTES as u64)
                    .read_until(b'\n', &mut line)
                    .await
                    .map_err(|_| failure("could not read display acknowledgement"))?;
                match Reply::parse(&line) {
                    Some(Reply::Running(target)) if target == request.target => {}
                    Some(Reply::Rejected(reason)) => return Err(failure(reason.code())),
                    _ => return Err(failure("invalid display acknowledgement")),
                }
            }
            Ok((reader, write))
        })
        .await
        .map_err(|_| failure("display acknowledgement timed out"))??;
        let lost = if effect {
            "outcome_unknown"
        } else {
            "display response unavailable"
        };
        let mut line = Vec::new();
        tokio::time::timeout(budget, async {
            if let Some(body) = body {
                write.write_all(body).await.map_err(|_| failure(lost))?;
            }
            (&mut reader)
                .take(display::REPLY_BYTES as u64)
                .read_until(b'\n', &mut line)
                .await
                .map_err(|_| failure(lost))?;
            display::parse_result(&line)
                .ok_or_else(|| failure(lost))?
                .map_err(|reason| failure(reason.code()))
        })
        .await
        .map_err(|_| failure(lost))?
    }
}
