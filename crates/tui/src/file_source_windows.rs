//! Windows stub for `file_source` (dropped-file drag/drop helper).
use serde::{Deserialize, Serialize};
use std::io;
use uuid::Uuid;

pub const INTERNAL_ARG: &str = "--internal-file-source-v1";
pub const BLOCK_BYTES: usize = 256 * 1024;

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

pub fn child_main() -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "file_source child is not used on Windows",
    ))
}

#[derive(Default)]
pub struct FileSourceHost;

impl FileSourceHost {
    pub fn start(&mut self, _paths: Vec<String>) -> io::Result<Uuid> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "local file_source is not supported on Windows TUI",
        ))
    }

    pub fn request(&mut self, _id: Uuid, _request: Request) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "unsupported"))
    }

    pub fn recheck(&mut self, _id: Uuid) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "unsupported"))
    }

    pub fn read_next(&mut self, _id: Uuid, _row: usize) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "unsupported"))
    }

    pub async fn poll_reply(&mut self, _id: Uuid) -> io::Result<Reply> {
        std::future::pending().await
    }

    pub fn retire(&mut self, _id: Uuid) -> io::Result<()> {
        Ok(())
    }

    pub fn reap(&mut self) -> io::Result<bool> {
        Ok(false)
    }

    pub fn retire_current(&mut self) -> io::Result<()> {
        Ok(())
    }

    pub async fn wait(&mut self) -> io::Result<()> {
        Ok(())
    }
}
