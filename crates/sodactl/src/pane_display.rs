use super::Failure;
use std::ffi::OsString;

const USAGE: &str = "Usage: sodactl display --features | list | close NAME | close --all\n       sodactl display set NAME [--kind panel|band] [--format text|markdown|html|script-html]\n                           [--text TEXT | --file PATH] [--title TITLE] [--size N] [--ttl-ms N] [--collapsed]";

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
    use super::{Failure, USAGE};
    use crate::pane_invocation::linux::scope;
    use serde_json::{Map, Value, json};
    use sodashitsu_display::{Command, limits};
    use sodashitsu_protocol::pane_invocation::{
        self, LINE_BYTES, Reply, Request,
        display::{self, Operation},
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

    fn failure(message: &str) -> Failure {
        Failure {
            name: "DisplayError",
            message: message.into(),
            code: 1,
        }
    }

    pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
        let operation = match args {
            [cmd] if cmd == "--features" => Operation::Features,
            [cmd] if cmd == "list" => Operation::List,
            [cmd, _] if cmd == "close" => Operation::Close,
            [cmd, _, ..] if cmd == "set" => Operation::Set,
            _ => return Err(Failure::input(USAGE)),
        };
        let (address, mut request) =
            scope().ok_or_else(|| failure("a running local pane is required"))?;
        let body = match operation {
            Operation::Features | Operation::List => None,
            Operation::Close => Some(if args[1] == "--all" {
                json!({"all": true})
            } else {
                json!({"name": utf8(&args[1])?})
            }),
            Operation::Set => Some(set_params(&args[1..])?),
        };
        let body = body
            .map(|mut body| {
                let params = body.as_object_mut().expect("display parameters");
                params.insert("paneId".into(), json!(request.target.pane_id));
                Command::from_value(operation.header(), Some(&body))
                    .map_err(|error| Failure::input(error.to_string()))?;
                body.as_object_mut()
                    .expect("display parameters")
                    .remove("paneId");
                let mut encoded = body.to_string().into_bytes();
                encoded.push(b'\n');
                if encoded.len() > limits::REQUEST_BYTES {
                    return Err(Failure::input("encoded display request exceeds 4 MiB"));
                }
                Ok::<_, Failure>(encoded)
            })
            .transpose()?;
        request.operation = pane_invocation::Operation::Display(operation);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(Failure::io)?;
        let result = runtime.block_on(exchange(&address, &request, body.as_deref()))?;
        writeln!(io::stdout().lock(), "{result}").map_err(Failure::io)
    }

    fn utf8(arg: &OsStr) -> Result<&str, Failure> {
        arg.to_str()
            .ok_or_else(|| Failure::input("display arguments must be UTF-8"))
    }

    fn set_params(args: &[OsString]) -> Result<Value, Failure> {
        let mut params = Map::new();
        params.insert("name".into(), json!(utf8(&args[0])?));
        let mut source = None;
        let mut options = args[1..].iter();
        while let Some(option) = options.next() {
            let option = utf8(option)?;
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
                "--size" => ("size", json!(unsigned(arg)?)),
                "--ttl-ms" => ("ttlMs", json!(unsigned(arg)?)),
                _ => return Err(Failure::input(USAGE)),
            };
            if params.insert(key.into(), value).is_some() {
                return Err(Failure::input(format!("duplicate {option}")));
            }
        }
        params.entry("kind").or_insert_with(|| json!("panel"));
        params.entry("format").or_insert_with(|| json!("text"));
        params.insert("content".into(), json!(content(source)?));
        Ok(Value::Object(params))
    }

    fn unsigned(arg: &OsStr) -> Result<u64, Failure> {
        let arg = utf8(arg)?;
        if arg.is_empty() || !arg.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(Failure::input(
                "display size and TTL require unsigned integers",
            ));
        }
        arg.parse()
            .map_err(|_| Failure::input("display size or TTL is out of range"))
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
            _ => {
                let stdin = io::stdin().lock();
                if stdin.is_terminal() {
                    return Err(Failure::input(
                        "pass --text, --file, or pipe display content to stdin",
                    ));
                }
                read_content(stdin)
            }
        }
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

    async fn exchange(
        address: &SocketAddr,
        request: &Request,
        body: Option<&[u8]>,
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
        let lost = if body.is_some() {
            "outcome_unknown"
        } else {
            "display response unavailable"
        };
        let mut line = Vec::new();
        tokio::time::timeout(
            if body.is_some() {
                Duration::from_secs(5)
            } else {
                timeout
            },
            async {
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
            },
        )
        .await
        .map_err(|_| failure(lost))?
    }
}
