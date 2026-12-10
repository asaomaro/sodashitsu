//! Bounded, resumable scans of one verified Codex parent rollout.
use super::{Record, Search, Sources, codex, conversation};
use crate::{
    READ_BYTES,
    codex_children::{Scan, Snapshot, Terminal},
};
use sha2::{Digest, Sha256};
use sodashitsu_persist::{Error, Kind, Result, Stage, file::Metadata, operation::Context};
use sodashitsu_protocol::agent_report::SessionId;
use std::{
    fmt::Write,
    path::{Path, PathBuf},
};

const PARENT_LIMIT: u64 = 512 * 1024 * 1024;

/// A caller-owned continuation. No partial fold is exposed as current children.
#[derive(Clone, Default)]
pub struct CodexParentScan {
    parent: Option<String>,
    expected_cwd: Option<PathBuf>,
    offset: u64,
    metadata: Option<Metadata>,
    checkpoint: Option<String>,
    namespace: Option<String>,
    fold: Option<Scan>,
}

pub struct CodexParentPage {
    pub status: &'static str,
    pub snapshot: Option<Snapshot>,
    pub terminals: Vec<Terminal>,
    pub namespace: Option<String>,
    pub scanning: bool,
    pub metadata: Option<Metadata>,
}

fn unavailable() -> CodexParentPage {
    CodexParentPage {
        status: "unavailable",
        snapshot: None,
        terminals: Vec::new(),
        namespace: None,
        scanning: false,
        metadata: None,
    }
}

/// File identity and the first observed revision form a namespace which stays
/// stable across append but changes on a reset, without a separate counter.
fn namespace(metadata: Metadata, checkpoint: &str, previous: Option<&str>) -> String {
    let mut hash = Sha256::new();
    hash.update(metadata.identity.device.to_be_bytes());
    hash.update(metadata.identity.inode.to_be_bytes());
    hash.update(metadata.len.to_be_bytes());
    hash.update(metadata.mtime.0.to_be_bytes());
    hash.update(metadata.mtime.1.to_be_bytes());
    hash.update(metadata.ctime.0.to_be_bytes());
    hash.update(metadata.ctime.1.to_be_bytes());
    hash.update(checkpoint.as_bytes());
    // A checkpoint-detected rewrite can share filesystem timestamps with its
    // predecessor. Preserve reset identity without a separate sequence counter.
    if let Some(previous) = previous {
        hash.update(previous.as_bytes());
    }
    let mut out = String::new();
    for byte in hash.finalize() {
        write!(&mut out, "{byte:02x}").expect("string formatting");
    }
    out
}

impl Sources {
    /// The input state belongs to the exact parent and source selected by the
    /// caller. A missing or unsafe record retires the previous continuation.
    pub fn codex_children(
        &self,
        context: &Context,
        session: &SessionId,
        expected_cwd: &Path,
        scan: CodexParentScan,
    ) -> Result<(CodexParentScan, CodexParentPage)> {
        context.ensure_live()?;
        if !expected_cwd.is_absolute() || self.invalid_codex_root {
            return Ok((CodexParentScan::default(), unavailable()));
        }
        let mut search = Search::default();
        let mut scan = Some(scan);
        let result = codex::visit(
            context,
            &mut search,
            self.codex.as_deref(),
            session.as_str(),
            PARENT_LIMIT,
            |search, record| {
                read_parent(
                    context,
                    search,
                    record,
                    session,
                    expected_cwd,
                    scan.take()
                        .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Read))?,
                )
            },
        )?;
        context.ensure_live()?;
        match result {
            Some(value) if !search.partial && !search.changed => Ok(value),
            _ => Ok((CodexParentScan::default(), unavailable())),
        }
    }
}

fn read_parent(
    context: &Context,
    search: &mut Search,
    record: Record<'_, '_>,
    session: &SessionId,
    expected_cwd: &Path,
    mut scan: CodexParentScan,
) -> Result<Option<(CodexParentScan, CodexParentPage)>> {
    let metadata = record.file.metadata();
    let same_parent = scan.parent.as_deref() == Some(session.as_str())
        && scan.expected_cwd.as_deref() == Some(expected_cwd);
    let same_file = scan.metadata.is_some_and(|old| {
        old.identity == metadata.identity
            && old.len <= metadata.len
            && (old.len != metadata.len || old == metadata)
    });
    let checkpoint_valid = if same_parent && same_file && scan.offset <= metadata.len {
        match &scan.checkpoint {
            Some(checkpoint) => {
                conversation::revision(context, &record.file, scan.offset)? == *checkpoint
            }
            None => scan.offset == 0,
        }
    } else {
        false
    };
    if !checkpoint_valid {
        let checkpoint = conversation::revision(context, &record.file, 0)?;
        scan = CodexParentScan {
            parent: Some(session.as_str().to_owned()),
            expected_cwd: Some(expected_cwd.to_path_buf()),
            offset: 0,
            metadata: None,
            checkpoint: Some(checkpoint.clone()),
            namespace: Some(namespace(metadata, &checkpoint, scan.namespace.as_deref())),
            fold: Some(Scan::new(session.as_str())),
        };
    }
    let length = (metadata.len - scan.offset).min(READ_BYTES as u64) as usize;
    let bytes = record
        .file
        .read_window_stable(context, scan.offset, length)?;
    context.ensure_live()?;
    let fold = scan
        .fold
        .as_mut()
        .ok_or_else(|| Error::new(Kind::IdentityChanged, Stage::Read))?;
    fold.consume(&bytes);
    scan.offset += length as u64;
    scan.checkpoint = Some(conversation::revision(context, &record.file, scan.offset)?);
    if !record.still_named(context, search)? {
        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
    }
    context.ensure_live()?;
    scan.metadata = Some(metadata);
    let fold = scan.fold.as_ref().expect("scan initialized");
    if fold.invalid() {
        return Ok(Some((CodexParentScan::default(), unavailable())));
    }
    if scan.offset < metadata.len || fold.partial() {
        return Ok(Some((
            scan,
            CodexParentPage {
                status: "pending",
                snapshot: None,
                terminals: Vec::new(),
                namespace: None,
                scanning: true,
                metadata: None,
            },
        )));
    }
    if fold.parent_cwd().map(Path::new) != Some(expected_cwd) {
        return Ok(Some((CodexParentScan::default(), unavailable())));
    }
    let mut snapshot = fold.snapshot();
    let Some(terminals) = fold.terminals() else {
        return Ok(Some((scan, unavailable())));
    };
    // Lifecycle alone says neither working nor the current turn's effort.
    if let Some(value) = &mut snapshot {
        for child in &mut value.items {
            child.state = Some("unknown");
            child.reasoning_effort = None;
            child.reasoning_effort_basis = None;
        }
    }
    let page = CodexParentPage {
        status: "ok",
        snapshot,
        terminals,
        namespace: scan.namespace.clone(),
        scanning: false,
        metadata: Some(metadata),
    };
    Ok(Some((scan, page)))
}

#[cfg(test)]
mod tests;
