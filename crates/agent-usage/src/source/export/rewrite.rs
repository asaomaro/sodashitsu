//! Verify the original bytes while writing a native record to a private sink.
use super::*;
use crate::{codex_session_matches, source::codex::HEADER_BYTES};
use serde::{
    Deserializer as _,
    de::{self, MapAccess, Visitor},
};
use std::{fmt, io::ErrorKind};

const NATIVE_BYTES: usize = 64 * 1024 * 1024;

/// The output is uncommitted until the complete input, digest and writer
/// succeed. The caller retains the verified input and its destination.
pub fn rewrite_verified_transfer(
    context: &Context,
    input: &BoundedFile<'_>,
    manifest: &Manifest,
    folder: &str,
    destination: &mut impl Write,
) -> Result<()> {
    let quoted = serde_json::value::to_raw_value(folder).map_err(|_| invalid_record())?;
    let mut output = Output {
        context,
        writer: destination,
        remaining: NATIVE_BYTES,
    };
    let mut codex_header =
        (manifest.engine == Engine::Codex).then(|| manifest.session_id.to_string());
    scan_archived(context, input, manifest, |line| {
        if let Some(session) = codex_header.take() {
            let header = rewrite_codex_header(context, line, &quoted, &session)?;
            raw_bytes(&mut output, &header)
        } else {
            rewrite_line(line, manifest.engine, &quoted, &mut output)
        }
    })
}

fn rewrite_codex_header(
    context: &Context,
    line: &[u8],
    folder: &RawValue,
    session: &str,
) -> Result<Vec<u8>> {
    let unavailable = || Error::new(Kind::Unsupported, Stage::Prepare);
    let mut header = Vec::new();
    let mut bounded = Output {
        context,
        writer: &mut header,
        remaining: HEADER_BYTES as usize,
    };
    match rewrite_line(line, Engine::Codex, folder, &mut bounded) {
        Err(error) if error.kind == Kind::TooLarge => return Err(unavailable()),
        result => result?,
    }
    if !codex_session_matches(&header, session) {
        return Err(unavailable());
    }
    Ok(header)
}

pub fn verify_archived_transfer(
    context: &Context,
    input: &BoundedFile<'_>,
    manifest: &Manifest,
) -> Result<()> {
    scan_archived(context, input, manifest, |_| Ok(()))
}

fn scan_archived(
    context: &Context,
    input: &BoundedFile<'_>,
    manifest: &Manifest,
    accept: impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    if input.metadata().len != manifest.bytes || !(1..=TRANSCRIPT_BYTES).contains(&manifest.bytes) {
        return Err(invalid_record());
    }
    let id = manifest.session_id.to_string();
    let mut transcript = Transcript::new(manifest.engine, &id);
    let incomplete = scan(
        context,
        manifest.bytes,
        &mut transcript,
        |offset, size| input.read_window_stable(context, offset, size),
        accept,
    )?;
    if incomplete || manifest.sha256 != <[u8; 32]>::from(transcript.hash.finalize()) {
        return Err(invalid_record());
    }
    context.ensure_live()
}

#[derive(Clone, Copy)]
enum Placement {
    Claude,
    Codex,
    CodexPayload,
}

struct Object<'a, W> {
    output: &'a mut W,
    folder: &'a RawValue,
    placement: Placement,
    failure: &'a mut Option<Error>,
}

impl<W: Write> Object<'_, W> {
    fn write<E: de::Error>(
        &mut self,
        action: impl FnOnce(&mut W) -> Result<()>,
    ) -> std::result::Result<(), E> {
        action(self.output).map_err(|error| {
            *self.failure = Some(error);
            E::custom("native record write failed")
        })
    }
}

impl<'de, W: Write> Visitor<'de> for Object<'_, W> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a native record object")
    }

    fn visit_map<M: MapAccess<'de>>(mut self, mut map: M) -> std::result::Result<(), M::Error> {
        let placement = self.placement;
        let folder = self.folder;
        let mut first = true;
        let mut had_cwd = false;
        self.write(|output| raw_bytes(output, b"{"))?;
        while let Some((name, raw)) = map.next_entry::<String, &'de RawValue>()? {
            self.write(|output| {
                if !first {
                    raw_bytes(output, b",")?;
                }
                serde_json::to_writer(&mut *output, &name).map_err(|error| {
                    error
                        .io_error_kind()
                        .map_or_else(invalid_record, |kind| output_error(kind.into()))
                })?;
                raw_bytes(output, b":")?;
                let raw = raw.get();
                let value = match (placement, name.as_str()) {
                    (Placement::Claude, "cwd") if raw.starts_with('"') => folder.get(),
                    (Placement::Codex, "payload") if raw.starts_with('{') => {
                        return write_object(raw, Placement::CodexPayload, folder, output);
                    }
                    (Placement::CodexPayload, "cwd") => {
                        had_cwd = true;
                        folder.get()
                    }
                    _ => raw,
                };
                raw_bytes(output, value.as_bytes())
            })?;
            first = false;
        }
        self.write(|output| {
            if matches!(placement, Placement::CodexPayload) && !had_cwd {
                if !first {
                    raw_bytes(output, b",")?;
                }
                raw_bytes(output, b"\"cwd\":")?;
                raw_bytes(output, folder.get().as_bytes())?;
            }
            raw_bytes(output, b"}")
        })
    }
}

fn write_object(
    json: &str,
    placement: Placement,
    folder: &RawValue,
    output: &mut impl Write,
) -> Result<()> {
    let mut failure = None;
    let mut parser = serde_json::Deserializer::from_str(json);
    let outcome = parser.deserialize_map(Object {
        output,
        folder,
        placement,
        failure: &mut failure,
    });
    if let Some(error) = failure {
        return Err(error);
    }
    outcome.map_err(|_| invalid_record())?;
    parser.end().map_err(|_| invalid_record())
}

fn rewrite_line(
    line: &[u8],
    engine: Engine,
    folder: &RawValue,
    output: &mut impl Write,
) -> Result<()> {
    let text = std::str::from_utf8(line).map_err(|_| invalid_record())?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let json = text.trim_end_matches(transcript_whitespace);
    if json.is_empty() {
        return Ok(());
    }
    match engine {
        Engine::Claude => write_object(json, Placement::Claude, folder, output)?,
        Engine::Codex => {
            let fields: Fields<'_> = serde_json::from_str(json).map_err(|_| invalid_record())?;
            if raw_matches(fields.kind, "session_meta") || raw_matches(fields.kind, "turn_context")
            {
                write_object(json, Placement::Codex, folder, output)?;
            } else {
                raw_bytes(output, json.as_bytes())?;
            }
        }
    }
    raw_bytes(output, b"\n")
}

fn raw_bytes(output: &mut impl Write, value: &[u8]) -> Result<()> {
    output.write_all(value).map_err(output_error)
}

fn output_error(error: io::Error) -> Error {
    match error.kind() {
        ErrorKind::FileTooLarge => Error::new(Kind::TooLarge, Stage::Prepare),
        ErrorKind::ConnectionAborted => Error::new(Kind::Cancelled, Stage::Prepare),
        ErrorKind::TimedOut => Error::new(Kind::TimedOut, Stage::Prepare),
        _ => Error::from_io(error, Stage::Prepare),
    }
}

struct Output<'a, W> {
    context: &'a Context,
    writer: &'a mut W,
    remaining: usize,
}

impl<W: Write> Write for Output<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.context.ensure_live().map_err(|error| {
            if error.kind == Kind::TimedOut {
                ErrorKind::TimedOut
            } else {
                ErrorKind::ConnectionAborted
            }
        })?;
        if bytes.len() > self.remaining {
            return Err(ErrorKind::FileTooLarge.into());
        }
        let count = self.writer.write(&bytes[..bytes.len().min(CHUNK_BYTES)])?;
        self.remaining -= count;
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}
