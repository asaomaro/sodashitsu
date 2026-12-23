use super::{
    Error, Media, Result,
    budget::{FILE_BYTES, QuestionBudget, Reservation, TEXT_BYTES},
    format::{Format, image_or_audio},
};
use base64::{Engine, engine::general_purpose::STANDARD};
#[cfg(unix)]
use nix::fcntl::OFlag;
use sodashitsu_persist::operation::Context;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::{
    fs::OpenOptions,
    io::{self, Read},
    path::Path,
};

pub(super) fn choice_format(path: &str, image: bool) -> Result<Format> {
    Format::from_extension(&extension(path))
        .filter(|format| {
            if image {
                format.image()
            } else {
                format.audio()
            }
        })
        .ok_or(Error::InvalidInput)
}

pub(super) fn view_format(path: &str, raw: bool) -> Format {
    let extension = extension(path);
    match extension.as_str() {
        "html" | "htm" => Format::Html,
        "md" | "markdown" if !raw => Format::Markdown,
        _ => Format::from_extension(&extension)
            .filter(|candidate| candidate.image())
            .unwrap_or(Format::Text),
    }
}

fn extension(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn verified(body: &[u8], format: Format) -> bool {
    match format {
        Format::Text | Format::Markdown | Format::Html => {
            !body.contains(&0) && std::str::from_utf8(body).is_ok()
        }
        _ => image_or_audio(body) == Some(format),
    }
}

pub(super) fn file(
    path: &str,
    format: Format,
    budget: QuestionBudget,
    context: &Context,
    after_reserve: impl FnOnce(),
) -> Result<Media> {
    let input = Path::new(path);
    if !input.is_absolute()
        || matches!(path.as_bytes(), [b'/' | b'\\', b'/' | b'\\', ..])
        || path.contains('\0')
    {
        return Err(Error::InvalidInput);
    }
    live(context)?;
    let mut reservation = budget.reserve();
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        let flags = (OFlag::O_NONBLOCK | OFlag::O_NOCTTY | OFlag::O_CLOEXEC).bits();
        options.custom_flags(flags);
    }
    let mut fd = options.open(input).map_err(|_| Error::InvalidInput)?;
    let metadata = fd.metadata().map_err(|_| Error::InvalidInput)?;
    if !metadata.is_file() {
        return Err(Error::InvalidInput);
    }
    let limit = match format {
        Format::Text | Format::Markdown => TEXT_BYTES,
        _ => FILE_BYTES,
    };
    let length = usize::try_from(metadata.len()).map_err(|_| Error::InvalidInput)?;
    reservation.grow(length, limit)?;
    after_reserve();
    live(context)?;
    let mut body = Vec::new();
    body.try_reserve_exact(length).map_err(|_| Error::Busy)?;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        live(context)?;
        let space = (limit + 1 - body.len()).min(buffer.len());
        match fd.read(&mut buffer[..space]) {
            Ok(0) => break,
            Ok(read) => append(&mut body, &buffer[..read], &mut reservation, limit)?,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Error::InvalidInput),
        }
    }
    drop(fd);
    live(context)?;
    if !verified(&body, format) {
        return Err(Error::InvalidInput);
    }
    body.shrink_to_fit();
    reservation.shrink(body.len());
    Ok(Media {
        body,
        format,
        _reservation: reservation,
    })
}

pub(super) fn append(
    body: &mut Vec<u8>,
    bytes: &[u8],
    reservation: &mut Reservation,
    limit: usize,
) -> Result<()> {
    reservation.grow(
        body.len()
            .checked_add(bytes.len())
            .ok_or(Error::InvalidInput)?,
        limit,
    )?;
    body.try_reserve_exact(bytes.len())
        .map_err(|_| Error::Busy)?;
    body.extend_from_slice(bytes);
    Ok(())
}

pub(super) fn data(input: &str, image: bool, budget: &QuestionBudget) -> Result<Media> {
    let (mime, content) = input
        .strip_prefix("data:")
        .and_then(|value| value.split_once(";base64,"))
        .ok_or(Error::InvalidInput)?;
    let format = Format::from_mime(mime)
        .filter(|format| {
            if image {
                format.image()
            } else {
                format.audio()
            }
        })
        .ok_or(Error::InvalidInput)?;
    if content.is_empty() || content.len() % 4 != 0 {
        return Err(Error::InvalidInput);
    }
    let padding = if content.ends_with("==") {
        2
    } else {
        usize::from(content.ends_with('='))
    };
    let length = content.len() / 4 * 3 - padding;
    let mut reservation = budget.reserve();
    reservation.grow(length, FILE_BYTES)?;
    let mut body = Vec::new();
    body.try_reserve_exact(length).map_err(|_| Error::Busy)?;
    body.resize(length, 0);
    if STANDARD.decode_slice(content, &mut body).ok() != Some(length) || !verified(&body, format) {
        return Err(Error::InvalidInput);
    }
    Ok(Media {
        body,
        format,
        _reservation: reservation,
    })
}

pub(super) fn text(text: String, budget: &QuestionBudget) -> Result<Media> {
    let format = Format::Text;
    if !verified(text.as_bytes(), format) {
        return Err(Error::InvalidInput);
    }
    let mut reservation = budget.reserve();
    reservation.grow(text.len(), TEXT_BYTES)?;
    Ok(Media {
        body: text.into_bytes(),
        format,
        _reservation: reservation,
    })
}

fn live(context: &Context) -> Result<()> {
    context.ensure_live().map_err(|_| Error::Closed)
}
