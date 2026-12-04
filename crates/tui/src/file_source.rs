//! Private, one-process-at-a-time source for bounded local file reads.
use serde::{Deserialize, Serialize};
use std::pin::Pin;
use std::{
    fs::File,
    io::{self, Read, Write},
    os::unix::{fs::MetadataExt, io::AsRawFd},
    path::Path,
    process::Stdio,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    process::{Child, Command},
};
use uuid::Uuid;

pub const INTERNAL_ARG: &str = "--internal-file-source-v1";
pub const BLOCK_BYTES: usize = 256 * 1024;
const MAX_FRAME: usize = BLOCK_BYTES * 4 + 32768;
const MAX_FILES: usize = 8;
const MAX_PATH: usize = 4096;
const MAX_TOTAL: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
}
#[derive(Debug, Serialize, Deserialize)]
pub enum Request {
    Inspect(Vec<String>),
    Recheck,
    Read(usize),
}
#[derive(Debug, Serialize, Deserialize)]
pub enum Reply {
    Inspected(Vec<FileInfo>),
    Rechecked,
    Block {
        row: usize,
        offset: u64,
        bytes: Vec<u8>,
        last: bool,
    },
    Error {
        row: Option<usize>,
        reason: String,
    },
}

#[derive(Clone, PartialEq, Eq)]
struct Identity {
    dev: u64,
    ino: u64,
    len: u64,
    mtime: i64,
    mtime_ns: i64,
    ctime: i64,
    ctime_ns: i64,
}
fn identity(file: &File) -> io::Result<Identity> {
    let m = file.metadata()?;
    if !m.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    Ok(Identity {
        dev: m.dev(),
        ino: m.ino(),
        len: m.len(),
        mtime: m.mtime(),
        mtime_ns: m.mtime_nsec(),
        ctime: m.ctime(),
        ctime_ns: m.ctime_nsec(),
    })
}
struct Row {
    file: File,
    identity: Identity,
    offset: u64,
}
struct Source {
    rows: Vec<Row>,
    next: usize,
    checked: bool,
}
impl Source {
    fn inspect(paths: Vec<String>) -> Result<(Self, Vec<FileInfo>), (Option<usize>, &'static str)> {
        use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
        use rustix::fs::{Mode, OFlags, open};
        if paths.is_empty() || paths.len() > MAX_FILES {
            return Err((None, "invalid count"));
        }
        let mut rows = Vec::new();
        let mut infos = Vec::new();
        let mut total = 0u64;
        for (i, path) in paths.iter().enumerate() {
            let p = Path::new(path);
            if path.len() > MAX_PATH || !p.is_absolute() || path.chars().any(|c| c.is_control() || matches!(c, '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')) { return Err((Some(i), "invalid path")); }
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|n| !n.is_empty())
                .ok_or((Some(i), "invalid name"))?;
            let normalized = sodashitsu_protocol::dropped_file::FileName::from_header(
                &URL_SAFE_NO_PAD.encode(name),
            )
            .map_err(|_| (Some(i), "invalid name"))?;
            let path_fd = open(p, OFlags::PATH | OFlags::CLOEXEC, Mode::empty())
                .map_err(|_| (Some(i), "open failed"))?;
            let pinned = File::from(path_fd);
            let before = identity(&pinned).map_err(|_| (Some(i), "not a regular file"))?;
            let fd = open(
                format!("/proc/self/fd/{}", pinned.as_raw_fd()).as_str(),
                OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(|_| (Some(i), "read open failed"))?;
            let file = File::from(fd);
            let actual = identity(&file).map_err(|_| (Some(i), "stat failed"))?;
            if before != actual {
                return Err((Some(i), "changed"));
            }
            total = total
                .checked_add(actual.len)
                .filter(|n| *n <= MAX_TOTAL)
                .ok_or((Some(i), "size limit"))?;
            infos.push(FileInfo {
                name: normalized.as_str().to_owned(),
                size: actual.len,
            });
            rows.push(Row {
                file,
                identity: actual,
                offset: 0,
            });
        }
        Ok((
            Self {
                rows,
                next: 0,
                checked: false,
            },
            infos,
        ))
    }
    fn recheck(&mut self) -> Result<(), (Option<usize>, &'static str)> {
        if self.checked {
            return Err((None, "unexpected recheck"));
        }
        for (i, row) in self.rows.iter().enumerate() {
            if identity(&row.file).ok().as_ref() != Some(&row.identity) {
                return Err((Some(i), "changed"));
            }
        }
        self.checked = true;
        Ok(())
    }
    fn read(&mut self, index: usize) -> Result<Reply, (Option<usize>, &'static str)> {
        if !self.checked || index != self.next || index >= self.rows.len() {
            return Err((Some(index), "unexpected read"));
        }
        let row = &mut self.rows[index];
        let offset = row.offset;
        let n = (row.identity.len - offset).min(BLOCK_BYTES as u64) as usize;
        let mut bytes = vec![0; n];
        row.file
            .read_exact(&mut bytes)
            .map_err(|_| (Some(index), "short read"))?;
        row.offset += n as u64;
        let last = row.offset == row.identity.len;
        if last {
            let mut extra = [0u8; 1];
            if row
                .file
                .read(&mut extra)
                .map_err(|_| (Some(index), "read failed"))?
                != 0
                || identity(&row.file).ok().as_ref() != Some(&row.identity)
            {
                return Err((Some(index), "changed"));
            }
            self.next += 1;
        }
        Ok(Reply::Block {
            row: index,
            offset,
            bytes,
            last,
        })
    }
}
fn write_frame<T: Serialize>(out: &mut impl Write, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    if bytes.len() > MAX_FRAME {
        return Err(io::Error::other("frame too large"));
    }
    out.write_all(&(bytes.len() as u32).to_be_bytes())?;
    out.write_all(&bytes)?;
    out.flush()
}
fn write_reply(out: &mut impl Write, reply: &Reply) -> io::Result<()> {
    if let Reply::Block {
        row,
        offset,
        bytes,
        last,
    } = reply
    {
        let len = 14 + bytes.len();
        out.write_all(&(len as u32).to_be_bytes())?;
        out.write_all(&[b'B'])?;
        out.write_all(&(*row as u32).to_be_bytes())?;
        out.write_all(&offset.to_be_bytes())?;
        out.write_all(&[u8::from(*last)])?;
        out.write_all(bytes)?;
    } else {
        let body = serde_json::to_vec(reply).map_err(io::Error::other)?;
        if body.len() + 1 > MAX_FRAME {
            return Err(io::Error::other("frame too large"));
        }
        out.write_all(&((body.len() + 1) as u32).to_be_bytes())?;
        out.write_all(&[b'J'])?;
        out.write_all(&body)?;
    }
    out.flush()
}
fn read_frame<T: for<'a> Deserialize<'a>>(input: &mut impl Read) -> io::Result<T> {
    let mut header = [0u8; 4];
    input.read_exact(&mut header)?;
    let n = u32::from_be_bytes(header) as usize;
    if n > MAX_FRAME {
        return Err(io::Error::other("frame too large"));
    }
    let mut bytes = vec![0; n];
    input.read_exact(&mut bytes)?;
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}
/// Entry point for the private subprocess. It never opens the terminal or server state.
pub fn child_main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut source: Option<Source> = None;
    loop {
        let request: Request = match read_frame(&mut input) {
            Ok(r) => r,
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(e) => return Err(e),
        };
        let result = match request {
            Request::Inspect(paths) if source.is_none() => {
                Source::inspect(paths).map(|(s, info)| {
                    source = Some(s);
                    Reply::Inspected(info)
                })
            }
            Request::Recheck => source
                .as_mut()
                .ok_or((None, "no source"))
                .and_then(|s| s.recheck().map(|()| Reply::Rechecked)),
            Request::Read(row) => source
                .as_mut()
                .ok_or((None, "no source"))
                .and_then(|s| s.read(row)),
            _ => Err((None, "unexpected request")),
        };
        let reply = result.unwrap_or_else(|(row, reason)| Reply::Error {
            row,
            reason: reason.into(),
        });
        write_reply(&mut output, &reply)?;
    }
}

struct Exchange {
    output: Vec<u8>,
    written: usize,
    header: [u8; 4],
    header_read: usize,
    input: Vec<u8>,
    input_read: usize,
}
struct Slot {
    id: Uuid,
    child: Option<Child>,
    input: Option<Pin<Box<dyn AsyncWrite + Send>>>,
    output: Option<Pin<Box<dyn AsyncRead + Send>>>,
    exchange: Option<Exchange>,
    retiring: bool,
}
fn exchange(request: Request) -> io::Result<Exchange> {
    let body = serde_json::to_vec(&request).map_err(io::Error::other)?;
    if body.len() > MAX_FRAME {
        return Err(io::Error::other("frame too large"));
    }
    let mut output = (body.len() as u32).to_be_bytes().to_vec();
    output.extend_from_slice(&body);
    Ok(Exchange {
        output,
        written: 0,
        header: [0; 4],
        header_read: 0,
        input: Vec::new(),
        input_read: 0,
    })
}
/// Owned by the entire normal TUI invocation, including viewer changes.
#[derive(Default)]
pub struct FileSourceHost {
    slot: Option<Slot>,
}
impl FileSourceHost {
    #[cfg(test)]
    pub(crate) fn test_inspected(id: Uuid) -> Self {
        Self {
            slot: Some(Slot {
                id,
                child: None,
                input: None,
                output: None,
                exchange: None,
                retiring: false,
            }),
        }
    }

    #[cfg(test)]
    pub(crate) fn test_finish_request(&mut self, id: Uuid) {
        let slot = self
            .slot
            .as_mut()
            .filter(|slot| slot.id == id)
            .expect("source slot");
        assert!(slot.exchange.take().is_some(), "source request expected");
    }

    pub fn start(&mut self, paths: Vec<String>) -> io::Result<Uuid> {
        self.reap()?;
        if self.slot.is_some() {
            return Err(io::Error::other("source busy"));
        }
        if paths.is_empty()
            || paths.len() > MAX_FILES
            || paths.iter().any(|path| path.len() > MAX_PATH)
        {
            return Err(io::Error::other("invalid paths"));
        }
        let pending = exchange(Request::Inspect(paths))?;
        let mut child = Command::new(std::env::current_exe()?)
            .arg(INTERNAL_ARG)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let id = Uuid::new_v4();
        let input = child
            .stdin
            .take()
            .map(|v| Box::pin(v) as Pin<Box<dyn AsyncWrite + Send>>);
        let output = child
            .stdout
            .take()
            .map(|v| Box::pin(v) as Pin<Box<dyn AsyncRead + Send>>);
        self.slot = Some(Slot {
            id,
            child: Some(child),
            input,
            output,
            exchange: Some(pending),
            retiring: false,
        });
        Ok(id)
    }
    pub fn request(&mut self, id: Uuid, request: Request) -> io::Result<()> {
        let slot = self
            .slot
            .as_mut()
            .filter(|s| s.id == id && !s.retiring && s.exchange.is_none())
            .ok_or_else(|| io::Error::other("source unavailable"))?;
        slot.exchange = Some(exchange(request)?);
        Ok(())
    }
    pub fn recheck(&mut self, id: Uuid) -> io::Result<()> {
        self.request(id, Request::Recheck)
    }
    pub fn read_next(&mut self, id: Uuid, row: usize) -> io::Result<()> {
        self.request(id, Request::Read(row))
    }
    /// Cancellation safe: all partial write/read positions remain in the host.
    pub async fn poll_reply(&mut self, id: Uuid) -> io::Result<Reply> {
        let slot = self
            .slot
            .as_mut()
            .filter(|s| s.id == id && !s.retiring)
            .ok_or_else(|| io::Error::other("source unavailable"))?;
        let ex = slot
            .exchange
            .as_mut()
            .ok_or_else(|| io::Error::other("no request"))?;
        let writer = slot
            .input
            .as_mut()
            .ok_or_else(|| io::Error::other("source closed"))?;
        while ex.written < ex.output.len() {
            let n = writer.write(&ex.output[ex.written..]).await?;
            if n == 0 {
                return Err(io::Error::from(io::ErrorKind::WriteZero));
            }
            ex.written += n;
        }
        let reader = slot
            .output
            .as_mut()
            .ok_or_else(|| io::Error::other("source closed"))?;
        while ex.header_read < 4 {
            let n = reader.read(&mut ex.header[ex.header_read..]).await?;
            if n == 0 {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
            }
            ex.header_read += n;
        }
        let len = u32::from_be_bytes(ex.header) as usize;
        if len > MAX_FRAME {
            return Err(io::Error::other("frame too large"));
        }
        if ex.input.is_empty() {
            ex.input.resize(len, 0);
        }
        while ex.input_read < len {
            let n = reader.read(&mut ex.input[ex.input_read..]).await?;
            if n == 0 {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
            }
            ex.input_read += n;
        }
        let result = match ex.input.first().copied() {
            Some(b'J') => serde_json::from_slice(&ex.input[1..]).map_err(io::Error::other),
            Some(b'B')
                if ex.input.len() >= 14
                    && ex.input.len() <= BLOCK_BYTES + 14
                    && ex.input[13] <= 1 =>
            {
                let row = u32::from_be_bytes(ex.input[1..5].try_into().unwrap()) as usize;
                let offset = u64::from_be_bytes(ex.input[5..13].try_into().unwrap());
                let last = ex.input[13] == 1;
                ex.input.drain(..14);
                Ok(Reply::Block {
                    row,
                    offset,
                    bytes: std::mem::take(&mut ex.input),
                    last,
                })
            }
            _ => Err(io::Error::other("invalid source reply")),
        };
        slot.exchange = None;
        result
    }
    /// Retires only the source; callers retain their transport and transfer state.
    pub fn retire(&mut self, id: Uuid) -> io::Result<()> {
        if let Some(slot) = self.slot.as_mut().filter(|s| s.id == id) {
            slot.input.take();
            slot.output.take();
            slot.exchange.take();
            slot.retiring = true;
            if let Some(child) = slot.child.as_mut() {
                match child.start_kill() {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::InvalidInput => {}
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(())
    }
    pub fn reap(&mut self) -> io::Result<bool> {
        if let Some(slot) = self.slot.as_mut() {
            if slot.retiring
                && match slot.child.as_mut() {
                    Some(child) => child.try_wait()?.is_some(),
                    None => true,
                }
            {
                self.slot = None;
            }
        }
        Ok(self.slot.is_none())
    }
    pub fn retire_current(&mut self) -> io::Result<()> {
        if let Some(id) = self.slot.as_ref().map(|slot| slot.id) {
            self.retire(id)?;
        }
        Ok(())
    }
    pub async fn wait(&mut self) -> io::Result<()> {
        if let Some(child) = self.slot.as_mut().and_then(|slot| slot.child.as_mut()) {
            child.wait().await?;
        }
        self.slot = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Cursor};

    #[tokio::test]
    async fn host_poll_reply_retains_partial_header_and_body_across_cancellation() {
        let id = Uuid::new_v4();
        let (parent_write, _peer_read) = tokio::io::duplex(4096);
        let (parent_read, mut peer_write) = tokio::io::duplex(4096);
        let mut host = FileSourceHost {
            slot: Some(Slot {
                id,
                child: None,
                input: Some(Box::pin(parent_write)),
                output: Some(Box::pin(parent_read)),
                exchange: Some(exchange(Request::Recheck).unwrap()),
                retiring: false,
            }),
        };
        let body = b"\"Rechecked\"";
        let header = ((body.len() + 1) as u32).to_be_bytes();
        peer_write.write_all(&header[..2]).await.unwrap();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(10), host.poll_reply(id))
                .await
                .is_err()
        );
        peer_write.write_all(&header[2..]).await.unwrap();
        peer_write.write_all(b"J\"Rec").await.unwrap();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(10), host.poll_reply(id))
                .await
                .is_err()
        );
        peer_write.write_all(b"hecked\"").await.unwrap();
        assert!(matches!(
            host.poll_reply(id).await.unwrap(),
            Reply::Rechecked
        ));
    }
    #[test]
    fn invalid_start_does_not_occupy_source_slot() {
        let mut host = FileSourceHost::default();
        assert!(host.start(vec!["x".repeat(MAX_PATH + 1)]).is_err());
        assert!(host.reap().unwrap());
    }

    #[test]
    fn source_pins_inode_and_checks_empty_and_last_block() {
        let dir = std::env::temp_dir().join(format!("soda-source-{}", Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let first = dir.join("first");
        let empty = dir.join("empty");
        let link = dir.join("link");
        fs::write(&first, b"original").unwrap();
        fs::write(&empty, b"").unwrap();
        std::os::unix::fs::symlink(&first, &link).unwrap();
        let (mut source, infos) = Source::inspect(vec![
            link.to_str().unwrap().into(),
            empty.to_str().unwrap().into(),
        ])
        .unwrap();
        fs::write(dir.join("replacement"), b"replacement").unwrap();
        fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(dir.join("replacement"), &link).unwrap();
        source.recheck().unwrap();
        assert_eq!(infos[1].size, 0);
        assert!(
            matches!(source.read(0).unwrap(), Reply::Block { bytes, last: true, .. } if bytes == b"original")
        );
        assert!(
            matches!(source.read(1).unwrap(), Reply::Block { bytes, last: true, .. } if bytes.is_empty())
        );
        assert!(source.read(1).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn source_recheck_rejects_change_and_non_regular() {
        let dir = std::env::temp_dir().join(format!("soda-source-{}", Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("f");
        fs::write(&file, b"a").unwrap();
        let (mut source, _) = Source::inspect(vec![file.to_str().unwrap().into()]).unwrap();
        fs::write(&file, b"changed").unwrap();
        assert!(source.recheck().is_err());
        assert!(Source::inspect(vec![dir.to_str().unwrap().into()]).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn framed_protocol_handles_short_reads_and_limits() {
        struct Short(Cursor<Vec<u8>>);
        impl Read for Short {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                let len = buf.len().min(1);
                std::io::Read::read(&mut self.0, &mut buf[..len])
            }
        }
        let mut encoded = Vec::new();
        write_frame(&mut encoded, &Request::Read(3)).unwrap();
        assert!(matches!(
            read_frame::<Request>(&mut Short(Cursor::new(encoded))).unwrap(),
            Request::Read(3)
        ));
        assert!(
            read_frame::<Request>(&mut Cursor::new(((MAX_FRAME + 1) as u32).to_be_bytes()))
                .is_err()
        );
    }
}
