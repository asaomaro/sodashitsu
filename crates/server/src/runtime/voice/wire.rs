//! Bounded, typed frames used by the fixed Python supervisor.
use super::Error;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use std::borrow::Cow;
use tokio::io::{AsyncBufRead, AsyncBufReadExt};
use uuid::Uuid;

const MAX_WAV_BYTES: usize = 12 * 1024 * 1024;
pub(super) const READY_BYTES: usize = 8192;
pub(super) const REPLY_BYTES: usize = MAX_WAV_BYTES * 4 / 3 + 4096;

pub(super) async fn read_line(
    reader: &mut (impl AsyncBufRead + Unpin),
    maximum: usize,
) -> Result<Vec<u8>, Error> {
    let mut line = Vec::new();
    loop {
        let chunk = reader.fill_buf().await.map_err(|_| Error::Closed)?;
        if chunk.is_empty() {
            return Err(if line.is_empty() {
                Error::Closed
            } else {
                Error::InvalidResponse
            });
        }
        let newline = chunk.iter().position(|&byte| byte == b'\n');
        let count = newline.map_or(chunk.len(), |position| position + 1);
        let needed = line.len() + count;
        if needed > maximum {
            return Err(Error::OutputLimit);
        }
        if needed > line.capacity() {
            let capacity = line.capacity().saturating_mul(2).clamp(needed, maximum);
            line.try_reserve_exact(capacity - line.len())
                .map_err(|_| Error::OutputLimit)?;
        }
        line.extend_from_slice(&chunk[..count]);
        reader.consume(count);
        if newline.is_some() {
            line.pop();
            return Ok(line);
        }
    }
}

pub(super) fn ready(bytes: &[u8], version: &str) -> Result<(), Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Ready<'a> {
        ready: bool,
        version: Option<&'a str>,
        gpu: Option<bool>,
        #[serde(borrow)]
        error: Option<Cow<'a, str>>,
    }
    let frame: Ready<'_> = serde_json::from_slice(bytes).map_err(|_| Error::InvalidResponse)?;
    if frame.ready
        && frame.version == Some(version)
        && frame.gpu == Some(false)
        && frame.error.is_none()
    {
        Ok(())
    } else {
        Err(Error::Unready)
    }
}

pub(super) fn wav(bytes: &[u8], id: Uuid) -> Result<Vec<u8>, Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Reply<'a> {
        id: &'a str,
        ok: bool,
        #[serde(borrow)]
        result: Option<Audio<'a>>,
        #[serde(borrow)]
        error: Option<Cow<'a, str>>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Audio<'a> {
        kind: &'a str,
        mime: &'a str,
        base64: &'a str,
    }
    let frame: Reply<'_> = serde_json::from_slice(bytes).map_err(|_| Error::InvalidResponse)?;
    if frame.id != id.as_hyphenated().encode_lower(&mut Uuid::encode_buffer()) {
        return Err(Error::InvalidResponse);
    }
    if !frame.ok && frame.result.is_none() && frame.error.is_some() {
        return Err(Error::Rejected);
    }
    let audio = frame
        .result
        .filter(|audio| {
            frame.ok && frame.error.is_none() && audio.kind == "bytes" && audio.mime == "audio/wav"
        })
        .ok_or(Error::InvalidResponse)?;
    if audio.base64.len() > MAX_WAV_BYTES * 4 / 3 {
        return Err(Error::OutputLimit);
    }
    let decoded = STANDARD
        .decode(audio.base64)
        .map_err(|_| Error::InvalidResponse)?;
    if !valid_wav(&decoded) {
        return Err(Error::InvalidResponse);
    }
    Ok(decoded)
}

pub(super) fn valid_wav(bytes: &[u8]) -> bool {
    if bytes.len() > MAX_WAV_BYTES {
        return false;
    }
    fn walk(bytes: &[u8]) -> Option<bool> {
        let header = bytes.get(..12)?;
        if &header[..4] != b"RIFF"
            || &header[8..12] != b"WAVE"
            || u32::from_le_bytes(header[4..8].try_into().ok()?) as usize != bytes.len() - 8
        {
            return Some(false);
        }
        let mut chunks = &bytes[12..];
        let mut alignment = None;
        let mut data = false;
        while !chunks.is_empty() {
            let header = chunks.get(..8)?;
            let size = u32::from_le_bytes(header[4..8].try_into().ok()?) as usize;
            let end = 8usize.checked_add(size)?;
            let rest = end.checked_add(size & 1)?;
            let content = chunks.get(8..end)?;
            match &header[..4] {
                b"fmt " if alignment.is_none() && !data => {
                    alignment = Some(pcm_alignment(content)?)
                }
                b"data" if !data && !content.is_empty() => {
                    if !size.is_multiple_of(alignment?) {
                        return Some(false);
                    }
                    data = true;
                }
                b"fmt " | b"data" => return Some(false),
                _ => {}
            }
            chunks = chunks.get(rest..)?;
        }
        Some(alignment.is_some() && data)
    }
    walk(bytes) == Some(true)
}

fn pcm_alignment(format: &[u8]) -> Option<usize> {
    let header = format.get(..16)?;
    let kind = u16::from_le_bytes(header[..2].try_into().ok()?);
    let channels = u16::from_le_bytes(header[2..4].try_into().ok()?);
    let rate = u32::from_le_bytes(header[4..8].try_into().ok()?);
    let byte_rate = u32::from_le_bytes(header[8..12].try_into().ok()?);
    let alignment = u16::from_le_bytes(header[12..14].try_into().ok()?);
    let bits = u16::from_le_bytes(header[14..16].try_into().ok()?);
    let supported = matches!((kind, bits), (1, 8 | 16 | 24 | 32) | (3, 32 | 64));
    (supported
        && alignment > 0
        && rate > 0
        && channels.checked_mul(bits / 8) == Some(alignment)
        && rate.checked_mul(alignment.into()) == Some(byte_rate))
    .then_some(alignment.into())
}
