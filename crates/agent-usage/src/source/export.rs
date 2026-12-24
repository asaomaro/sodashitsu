//! Capture complete lines from the exact source that the current pane reports.
mod rewrite;
use super::{BoundedFile, FileType, ParentDir, ReadPolicy, Record, Sources, current_uid};
pub use rewrite::{rewrite_verified_transfer, verify_archived_transfer};
use serde::Deserialize;
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};
use sodashitsu_persist::{Error, Kind, Result, Stage, operation::Context};
use sodashitsu_protocol::{
    agent_report::{Engine, SessionId},
    agent_transfer::{
        CHUNK_BYTES, MEMORY_BYTES, MEMORY_FILE_BYTES, MEMORY_FILES, Manifest, Memory, MemoryName,
        Start, TRANSCRIPT_BYTES, Warning,
    },
};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{self, Write},
    path::Path,
};

fn read_exact_at_cross(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        file.read_exact_at(buf, offset)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;
        let mut pos = 0;
        while pos < buf.len() {
            let n = file.seek_read(&mut buf[pos..], offset + pos as u64)?;
            if n == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "failed to fill whole buffer",
                ));
            }
            pos += n;
        }
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (file, buf, offset);
        Err(io::Error::new(io::ErrorKind::Unsupported, "unsupported"))
    }
}

const MEMORY_ENTRIES: usize = 1024;
const MEMORY_NAME_BYTES: usize = 128 * 1024;

impl Sources {
    /// The caller owns the destination and may publish it only on success.
    pub fn export(
        &self,
        context: &Context,
        request: &Start,
        destination: &mut impl Write,
    ) -> Result<Option<Manifest>> {
        let id = request.session_id.to_string();
        let session = SessionId::parse(&id).ok_or_else(invalid_record)?;
        let (manifest, _) = self.with_conversation_record(
            context,
            request.engine.into(),
            &session,
            TRANSCRIPT_BYTES,
            |search, record| {
                let file = &record.file;
                let mut manifest = capture(context, request, &id, file, destination)?;
                if request.engine == Engine::Claude {
                    collect_memories(context, &record, &mut manifest, destination)?;
                } else {
                    manifest.warnings.insert(Warning::CodexGlobalMemoryExcluded);
                }
                if !record.still_named(context, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                Ok(manifest)
            },
        )?;
        Ok(manifest)
    }
}

fn capture(
    context: &Context,
    request: &Start,
    session: &str,
    file: &BoundedFile<'_>,
    destination: &mut impl Write,
) -> Result<Manifest> {
    let mut transcript = Transcript::new(request.engine, session);
    let incomplete = scan(
        context,
        file.metadata().len,
        &mut transcript,
        |offset, size| file.read_window_stable(context, offset, size),
        |line| {
            destination
                .write_all(line)
                .map_err(|e| Error::from_io(e, Stage::Prepare))
        },
    )?;
    let mut warnings = BTreeSet::new();
    if incomplete {
        warnings.insert(Warning::IncompleteTail);
    }
    Ok(Manifest {
        engine: request.engine,
        session_id: request.session_id,
        source_pane_id: request.pane_id,
        bytes: transcript.bytes,
        sha256: transcript.hash.finalize().into(),
        memories: Vec::new(),
        warnings,
    })
}

/// Verify one completed anonymous transfer. The caller owns exclusive access
/// to the file and retains that ownership through copying the verified bytes.
pub fn verify_transfer(context: &Context, file: &File, manifest: &Manifest) -> Result<()> {
    if !(1..=TRANSCRIPT_BYTES).contains(&manifest.bytes)
        || manifest.memories.len() > MEMORY_FILES
        || (manifest.engine == Engine::Codex && !manifest.memories.is_empty())
    {
        return Err(invalid_record());
    }
    let mut memory_bytes = 0;
    for memory in &manifest.memories {
        if memory.bytes > MEMORY_FILE_BYTES {
            return Err(invalid_record());
        }
        memory_bytes += memory.bytes;
    }
    context.ensure_live()?;
    if memory_bytes > MEMORY_BYTES
        || file
            .metadata()
            .map_err(|e| Error::from_io(e, Stage::Read))?
            .len()
            != manifest.bytes + memory_bytes
    {
        return Err(invalid_record());
    }

    let mut read = |offset, count| {
        context.ensure_live()?;
        let mut window = vec![0; count];
        read_exact_at_cross(file, &mut window, offset)
            .map_err(|e| Error::from_io(e, Stage::Read))?;
        context.ensure_live()?;
        Ok(window)
    };
    let session = manifest.session_id.to_string();
    let mut transcript = Transcript::new(manifest.engine, &session);
    let incomplete = scan(context, manifest.bytes, &mut transcript, &mut read, |_| {
        Ok(())
    })?;
    if incomplete || manifest.sha256 != <[u8; 32]>::from(transcript.hash.finalize()) {
        return Err(invalid_record());
    }

    let mut offset = manifest.bytes;
    for memory in &manifest.memories {
        let bytes = read(offset, memory.bytes as usize)?;
        if std::str::from_utf8(&bytes).is_err() || bytes.contains(&0) {
            return Err(invalid_record());
        }
        offset += memory.bytes;
    }
    context.ensure_live()
}

fn scan(
    context: &Context,
    size: u64,
    transcript: &mut Transcript<'_>,
    mut read: impl FnMut(u64, usize) -> Result<Vec<u8>>,
    mut accept: impl FnMut(&[u8]) -> Result<()>,
) -> Result<bool> {
    let mut offset = 0;
    let mut line = Vec::new();
    while offset < size {
        let window = read(offset, (size - offset).min(CHUNK_BYTES as u64) as usize)?;
        for piece in window.split_inclusive(|byte| *byte == b'\n') {
            context.ensure_live()?;
            if line.is_empty() && piece.ends_with(b"\n") {
                transcript.line(piece)?;
                accept(piece)?;
                continue;
            }
            let needed = line.len() + piece.len();
            if needed > line.capacity() {
                let capacity = needed.max(line.capacity() * 2).min(size as usize);
                line.try_reserve_exact(capacity - line.len())
                    .map_err(|_| Error::new(Kind::Allocation, Stage::Read))?;
            }
            line.extend_from_slice(piece);
            if piece.ends_with(b"\n") {
                transcript.line(&line)?;
                accept(&line)?;
                line.clear();
            }
        }
        offset += window.len() as u64;
    }
    if !transcript.has_session {
        return Err(invalid_record());
    }
    Ok(!line.is_empty())
}

struct Transcript<'a> {
    engine: Engine,
    session: &'a str,
    hash: Sha256,
    bytes: u64,
    has_session: bool,
    trailing_blank: bool,
}

impl<'a> Transcript<'a> {
    fn new(engine: Engine, session: &'a str) -> Self {
        Self {
            engine,
            session,
            hash: Sha256::new(),
            bytes: 0,
            has_session: false,
            trailing_blank: false,
        }
    }

    fn line(&mut self, line: &[u8]) -> Result<()> {
        let text = std::str::from_utf8(line).map_err(|_| invalid_record())?;
        let text = if self.bytes == 0 {
            text.strip_prefix('\u{feff}').unwrap_or(text)
        } else {
            text
        };
        let json = text.trim_end_matches(transcript_whitespace);
        if json.is_empty() {
            // Fixed TypeScript trims whitespace at the end before validating;
            // retain its original bytes, but reject a blank between records.
            if self.bytes == 0 {
                return Err(invalid_record());
            }
            self.trailing_blank = true;
        } else {
            if self.trailing_blank || !json.trim_start_matches(json_whitespace).starts_with('{') {
                return Err(invalid_record());
            }
            let fields: Fields<'_> = serde_json::from_str(json).map_err(|_| invalid_record())?;
            // Non-JSON whitespace left by the writer is accepted only as
            // trailing whitespace of the whole record, like trimEnd().
            self.trailing_blank = text[json.len()..].chars().any(|ch| !json_whitespace(ch));
            match self.engine {
                Engine::Claude => {
                    if let Some(value) = fields.session.filter(|raw| raw.get().starts_with('"')) {
                        if !raw_matches(Some(value), self.session) {
                            return Err(invalid_record());
                        }
                        self.has_session = true;
                    }
                }
                Engine::Codex => {
                    let header = raw_matches(fields.kind, "session_meta");
                    if !header && self.bytes == 0 {
                        return Err(invalid_record());
                    }
                    if header {
                        let payload = fields.payload.ok_or_else(invalid_record)?;
                        if !payload.get().starts_with('{') {
                            return Err(invalid_record());
                        }
                        let payload: CodexHeader<'_> =
                            serde_json::from_str(payload.get()).map_err(|_| invalid_record())?;
                        if !raw_matches(payload.id, self.session) {
                            return Err(invalid_record());
                        }
                        self.has_session = true;
                    }
                }
            }
        }
        self.hash.update(line);
        self.bytes += line.len() as u64;
        Ok(())
    }
}

#[derive(Deserialize)]
struct Fields<'a> {
    #[serde(borrow, rename = "sessionId")]
    session: Option<&'a RawValue>,
    #[serde(borrow, rename = "type")]
    kind: Option<&'a RawValue>,
    #[serde(borrow)]
    payload: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct CodexHeader<'a> {
    #[serde(borrow)]
    id: Option<&'a RawValue>,
}

fn raw_matches(raw: Option<&RawValue>, expected: &str) -> bool {
    raw.is_some_and(|raw| {
        raw.get().len() <= 2 + 6 * expected.len()
            && serde_json::from_str::<String>(raw.get()).is_ok_and(|text| text == expected)
    })
}

fn json_whitespace(ch: char) -> bool {
    matches!(ch, ' ' | '\t' | '\n' | '\r')
}

fn transcript_whitespace(ch: char) -> bool {
    // ECMAScript WhiteSpace and LineTerminator, used by the source trimEnd().
    matches!(
        ch,
        '\u{0009}'..='\u{000d}'
            | ' '
            | '\u{00a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'..='\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

fn invalid_record() -> Error {
    Error::new(Kind::Io(io::ErrorKind::InvalidData), Stage::Read)
}

fn collect_memories(
    context: &Context,
    record: &Record<'_, '_>,
    manifest: &mut Manifest,
    destination: &mut impl Write,
) -> Result<()> {
    let memory_dir = match ParentDir::open_child(context, record.parent, Path::new("memory")) {
        Ok(parent) => parent,
        Err(e) if e.kind == Kind::Io(io::ErrorKind::NotFound) => return Ok(()),
        Err(e) => {
            memory_warning(e, &mut manifest.warnings)?;
            return Ok(());
        }
    };
    let mut names = match memory_dir.names(
        context,
        MEMORY_ENTRIES,
        MEMORY_NAME_BYTES,
        context.deadline(),
    ) {
        Ok(names) => names,
        Err(e) => {
            memory_warning(e, &mut manifest.warnings)?;
            return Ok(());
        }
    };
    if names.limited {
        manifest.warnings.insert(Warning::MemoryLimit);
    }
    names.names.sort_unstable();
    let uid = current_uid()?;
    let mut total = 0;
    let mut used = BTreeSet::new();
    for file in names.names {
        context.ensure_live()?;
        let Some(name) = file
            .to_str()
            .and_then(|name| MemoryName::parse(name.to_owned()))
        else {
            continue;
        };
        let folded = name.as_str().to_ascii_lowercase();
        if used.contains(&folded) {
            continue;
        }
        let bytes = match read_memory(context, &memory_dir, Path::new(&file), uid) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => continue,
            Err(e) => {
                memory_warning(e, &mut manifest.warnings)?;
                continue;
            }
        };
        let size = bytes.len() as u64;
        if manifest.memories.len() == MEMORY_FILES || total + size > MEMORY_BYTES {
            manifest.warnings.insert(Warning::MemoryLimit);
            break;
        }
        destination
            .write_all(&bytes)
            .map_err(|e| Error::from_io(e, Stage::Prepare))?;
        used.insert(folded);
        total += size;
        manifest.memories.push(Memory { name, bytes: size });
    }
    Ok(())
}

fn read_memory(
    context: &Context,
    parent: &ParentDir<'_>,
    name: &Path,
    uid: u32,
) -> Result<Option<Vec<u8>>> {
    let meta = parent.entry_metadata(context, name)?;
    if meta.file_type != FileType::Regular {
        return Ok(None);
    }
    let file = BoundedFile::open_at(
        context,
        parent,
        name,
        ReadPolicy {
            max_bytes: MEMORY_FILE_BYTES as usize,
            expected_uid: Some(uid),
            forbidden_mode: 0o022,
        },
    )?;
    if file.metadata() != meta || meta.links != 1 {
        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
    }
    let content = file.read_stable(context)?;
    if parent.entry_metadata(context, name)? != meta {
        return Err(Error::new(Kind::IdentityChanged, Stage::Read));
    }
    if content.contains(&0) || std::str::from_utf8(&content).is_err() {
        return Err(invalid_record());
    }
    let mut content = content;
    if content.starts_with(&[0xef, 0xbb, 0xbf]) {
        content.drain(..3);
    }
    Ok(Some(content))
}

fn memory_warning(error: Error, warnings: &mut BTreeSet<Warning>) -> Result<()> {
    if error.kind == Kind::TooLarge {
        warnings.insert(Warning::MemoryLimit);
        Ok(())
    } else if super::expected_io_error(error) {
        warnings.insert(Warning::MemoryUnreadable);
        Ok(())
    } else {
        Err(error)
    }
}

#[cfg(test)]
mod tests;
