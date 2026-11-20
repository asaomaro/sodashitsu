//! Read a single question from stdin, send it to the current pane and await its result.
use super::Failure;
use std::ffi::OsString;

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let timeout = timeout(args)?;
    #[cfg(target_os = "linux")]
    return linux::run(timeout);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = timeout;
        Err(Failure {
            name: "PaneQuestionError",
            message: "current pane questions require Linux".into(),
            code: 1,
        })
    }
}

fn timeout(args: &[OsString]) -> Result<u64, Failure> {
    use sodashitsu_protocol::pane_question::{DEFAULT_TIMEOUT_MS, valid_timeout};

    match args {
        [] => Ok(DEFAULT_TIMEOUT_MS),
        [option, millis] if option == "--timeout" => {
            let millis = millis
                .to_str()
                .filter(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
                .and_then(|text| text.parse().ok())
                .filter(|&millis| valid_timeout(millis))
                .ok_or_else(|| {
                    Failure::input("expected a timeout from 100 to 600000 milliseconds")
                })?;
            Ok(millis)
        }
        _ => Err(Failure::input("expected sodactl ask [--timeout MS]")),
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::Failure;
    use crate::pane_invocation::linux::scope;
    use sodashitsu_protocol::{
        pane_invocation::{Operation, Reply, Request},
        pane_question::{
            Definition, Error as DefinitionError, FORM_BYTES, Open, Outcome, RESULT_LINE_BYTES,
        },
    };
    use std::{
        env,
        io::{self, Read, Write},
        path::{Path, PathBuf},
        time::Duration,
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::UnixStream,
    };

    fn network(message: &'static str) -> Failure {
        Failure {
            name: "PaneQuestionError",
            message: message.into(),
            code: 1,
        }
    }

    pub(super) fn run(timeout_ms: u64) -> Result<(), Failure> {
        let mut definition = Vec::new();
        io::stdin()
            .lock()
            .take(FORM_BYTES as u64 + 1)
            .read_to_end(&mut definition)
            .map_err(Failure::io)?;
        let mut definition = Definition::parse(&definition)
            .map_err(|_| Failure::input("invalid pane question definition"))?;
        if definition.has_views() {
            return Err(Failure::input("invalid pane question definition"));
        }
        definition
            .resolve_paths(resolve_file)
            .map_err(|_| Failure::input("invalid pane question definition"))?;
        let open = Open::with_definition(timeout_ms, definition)
            .map_err(|_| Failure::input("invalid question timeout"))?;
        let bytes = open
            .encode()
            .map_err(|_| Failure::input("invalid pane question definition"))?;
        let (_, form, _) = open.into_parts();
        let (address, mut header) =
            scope().ok_or_else(|| network("current pane environment is invalid"))?;
        header.operation = Operation::Ask;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| network("current pane client could not start"))?;
        let outcome = runtime.block_on(async {
            tokio::time::timeout(
                Duration::from_millis(timeout_ms) + Duration::from_secs(5),
                exchange(&address, &header, &bytes, nix::unistd::geteuid().as_raw()),
            )
            .await
            .map_err(|_| network("current pane question timed out"))?
        })?;
        form.check_outcome(&outcome)
            .map_err(|_| network("current pane answer is invalid"))?;
        let result = outcome
            .encode()
            .map_err(|_| network("current pane question result is invalid"))?;
        let mut stdout = io::stdout().lock();
        stdout.write_all(&result).map_err(Failure::io)?;
        stdout.flush().map_err(Failure::io)
    }

    fn resolve_file(source: &str) -> Result<String, DefinitionError> {
        let file = Path::new(source);
        if file.is_absolute() {
            return Ok(source.to_owned());
        }
        let absolute = if let Some(relative) = source.strip_prefix("~/") {
            let home = env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|home| home.is_absolute())
                .ok_or(DefinitionError::Invalid)?;
            if Path::new(relative).is_absolute() {
                return Err(DefinitionError::Invalid);
            }
            home.join(relative)
        } else {
            env::current_dir()
                .map_err(|_| DefinitionError::Invalid)?
                .join(file)
        };
        absolute
            .into_os_string()
            .into_string()
            .map_err(|_| DefinitionError::Invalid)
    }

    async fn exchange(
        address: &tokio::net::unix::SocketAddr,
        header: &Request,
        body: &[u8],
        uid: u32,
    ) -> Result<Outcome, Failure> {
        let mut stream = UnixStream::connect_addr(address)
            .await
            .map_err(|_| network("current pane socket is unavailable"))?;
        if !stream.peer_cred().is_ok_and(|peer| peer.uid() == uid) {
            return Err(network("current pane socket owner does not match"));
        }
        let sent = async {
            stream.write_all(&header.encode()).await?;
            stream.write_all(body).await
        };
        tokio::time::timeout(Duration::from_secs(3), sent)
            .await
            .map_err(|_| network("current pane question could not be sent"))?
            .map_err(|_| network("current pane question could not be sent"))?;
        let mut reply = Vec::new();
        stream
            .take(RESULT_LINE_BYTES as u64 + 1)
            .read_to_end(&mut reply)
            .await
            .map_err(|_| network("current pane question reply could not be read"))?;
        match Reply::parse(&reply) {
            Some(Reply::Rejected(failure)) => Err(network(failure.code())),
            Some(_) => Err(network("current pane question reply is invalid")),
            None => Outcome::parse(&reply)
                .map_err(|_| network("current pane question reply is invalid")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_must_be_in_range_and_other_arguments_are_rejected() {
        assert_eq!(timeout(&[]).unwrap(), 540_000);
        for (text, expected) in [
            ("100", Some(100)),
            ("600000", Some(600000)),
            ("99", None),
            ("+100", None),
            ("600001", None),
        ] {
            assert_eq!(timeout(&["--timeout".into(), text.into()]).ok(), expected);
        }
        assert!(timeout(&["--other".into(), "100".into()]).is_err());
    }
}
