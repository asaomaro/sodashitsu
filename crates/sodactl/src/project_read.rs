use crate::Failure;
use sodashitsu_protocol::pane_invocation::project_read;
use std::ffi::OsString;

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    let [file, read, option, path] = args else {
        return Err(Failure::input(
            "expected sodactl work file read --path PATH",
        ));
    };
    if file != "file" || read != "read" || option != "--path" {
        return Err(Failure::input(
            "expected sodactl work file read --path PATH",
        ));
    }
    let path = path
        .to_str()
        .filter(|path| project_read::valid_path(path))
        .ok_or_else(|| Failure::input("path must be a project-relative UTF-8 file path"))?;
    #[cfg(target_os = "linux")]
    return linux::run(path);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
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
    use super::{Failure, project_read, unavailable};
    use crate::pane_invocation::linux::scope;
    use sodashitsu_protocol::pane_invocation::{LINE_BYTES, Operation, Reply};
    use std::io::{self, Write};
    use tokio::{
        io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
        net::UnixStream,
    };

    pub(super) fn run(path: &str) -> Result<(), Failure> {
        let body = project_read::encode_request(path)
            .ok_or_else(|| Failure::input("path exceeds the request budget"))?;
        let (address, mut request) =
            scope().ok_or_else(|| unavailable("current pane environment is invalid"))?;
        request.operation = Operation::ProjectRead;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| unavailable("project read client could not start"))?;
        let text = runtime.block_on(async {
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
                    .map_err(|_| unavailable("project read header could not be sent"))?;
                let mut line = Vec::new();
                (&mut reader)
                    .take(LINE_BYTES as u64 + 1)
                    .read_until(b'\n', &mut line)
                    .await
                    .map_err(|_| unavailable("project read acknowledgement could not be read"))?;
                match Reply::parse(&line) {
                    Some(Reply::Running(target)) if target == request.target => {}
                    Some(Reply::Rejected(reason)) => return Err(unavailable(reason.code())),
                    _ => return Err(unavailable("project read acknowledgement is invalid")),
                }
                write
                    .write_all(&body)
                    .await
                    .map_err(|_| unavailable("project read request could not be sent"))?;
                line.clear();
                reader
                    .take(project_read::REPLY_LINE_BYTES as u64 + 1)
                    .read_to_end(&mut line)
                    .await
                    .map_err(|_| unavailable("project read reply could not be read"))?;
                if let Some(Reply::Rejected(reason)) = Reply::parse(&line) {
                    return Err(unavailable(reason.code()));
                }
                project_read::parse_reply(path, &line)
                    .ok_or_else(|| unavailable("project read reply is invalid"))
            })
            .await
            .map_err(|_| unavailable("project read timed out"))?
        })?;
        let mut stdout = io::stdout().lock();
        writeln!(stdout, "{}", serde_json::json!({"path":path,"text":text}))
            .map_err(Failure::io)?;
        stdout.flush().map_err(Failure::io)
    }
}
