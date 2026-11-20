#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    Png,
    Jpeg,
    Gif,
    Webp,
    Avif,
    Svg,
    Wav,
    Mp3,
    Ogg,
    M4a,
    Aac,
    Flac,
    Text,
    Markdown,
    Html,
}

impl Format {
    pub(super) fn image(self) -> bool {
        matches!(
            self,
            Self::Png | Self::Jpeg | Self::Gif | Self::Webp | Self::Avif | Self::Svg
        )
    }

    pub(super) fn audio(self) -> bool {
        matches!(
            self,
            Self::Wav | Self::Mp3 | Self::Ogg | Self::M4a | Self::Aac | Self::Flac
        )
    }

    pub(super) fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
            Self::Avif => "image/avif",
            Self::Svg => "image/svg+xml",
            Self::Wav => "audio/wav",
            Self::Mp3 => "audio/mpeg",
            Self::Ogg => "audio/ogg",
            Self::M4a => "audio/mp4",
            Self::Aac => "audio/aac",
            Self::Flac => "audio/flac",
            Self::Text => "text/plain; charset=utf-8",
            Self::Markdown => "text/markdown; charset=utf-8",
            Self::Html => "text/html; charset=utf-8",
        }
    }

    pub(super) fn from_extension(extension: &str) -> Option<Self> {
        Some(match extension {
            "png" => Self::Png,
            "jpg" | "jpeg" => Self::Jpeg,
            "gif" => Self::Gif,
            "webp" => Self::Webp,
            "avif" => Self::Avif,
            "svg" => Self::Svg,
            "wav" => Self::Wav,
            "mp3" => Self::Mp3,
            "ogg" | "oga" | "opus" => Self::Ogg,
            "m4a" => Self::M4a,
            "aac" => Self::Aac,
            "flac" => Self::Flac,
            _ => return None,
        })
    }

    pub(super) fn from_mime(mime: &str) -> Option<Self> {
        Some(match mime {
            "image/png" => Self::Png,
            "image/jpeg" => Self::Jpeg,
            "image/gif" => Self::Gif,
            "image/webp" => Self::Webp,
            "image/avif" => Self::Avif,
            "image/svg+xml" => Self::Svg,
            "audio/wav" | "audio/x-wav" | "audio/wave" => Self::Wav,
            "audio/mpeg" | "audio/mp3" => Self::Mp3,
            "audio/ogg" | "audio/opus" => Self::Ogg,
            "audio/mp4" | "audio/x-m4a" => Self::M4a,
            "audio/aac" => Self::Aac,
            "audio/flac" => Self::Flac,
            _ => return None,
        })
    }
}

pub(super) fn image_or_audio(body: &[u8]) -> Option<Format> {
    use Format::*;

    let [first, second, ..] = body else {
        return None;
    };
    if body.len() < 4 {
        return None;
    }
    if body.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(Png);
    }
    if body.starts_with(b"\xff\xd8\xff") {
        return Some(Jpeg);
    }
    if body.starts_with(b"GIF87a") || body.starts_with(b"GIF89a") {
        return Some(Gif);
    }
    if body.starts_with(b"RIFF") {
        match body.get(8..12) {
            Some(b"WEBP") => return Some(Webp),
            Some(b"WAVE") => return Some(Wav),
            _ => {}
        }
    }
    if body.starts_with(b"OggS") {
        return Some(Ogg);
    }
    if body.starts_with(b"fLaC") {
        return Some(Flac);
    }
    if body.starts_with(b"ID3") {
        return Some(Mp3);
    }
    if body.get(4..8) == Some(b"ftyp")
        && let Some(major) = body.get(8..12)
    {
        let size = u32::from_be_bytes(body[..4].try_into().expect("ftyp size")) as usize;
        if !(16..=4096).contains(&size) || size % 4 != 0 {
            return None;
        }
        let mut compatible = body.get(16..size)?.chunks_exact(4);
        if matches!(major, b"avif" | b"avis") || compatible.clone().any(|brand| brand == b"avif") {
            return Some(Avif);
        }
        if matches!(major, b"M4A " | b"M4B ")
            || matches!(major, b"isom" | b"mp41" | b"mp42")
                && compatible.any(|brand| matches!(brand, b"M4A " | b"M4B "))
        {
            return Some(M4a);
        }
        return None;
    }
    if *first == 0xff {
        if second & 0xf6 == 0xf0 {
            return Some(Aac);
        }
        if second & 0xe0 == 0xe0 && (second >> 1) & 3 != 0 && (second >> 3) & 3 != 1 {
            return Some(Mp3);
        }
    }
    svg(body).then_some(Svg)
}

fn svg(body: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&body[..body.len().min(8192)]);
    let mut cursor = head.strip_prefix('\u{feff}').unwrap_or(&head);
    for _ in 0..32 {
        cursor = cursor.trim_start();
        let marker = if cursor.starts_with("<?") {
            "?>"
        } else if cursor.starts_with("<!--") {
            "-->"
        } else if cursor
            .get(..9)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("<!DOCTYPE"))
        {
            if matches!((cursor.find('['), cursor.find('>')), (Some(open), Some(close)) if open < close)
            {
                "]>"
            } else {
                ">"
            }
        } else {
            return cursor
                .strip_prefix("<svg")
                .and_then(|rest| rest.chars().next())
                .is_some_and(|next| next.is_whitespace() || matches!(next, '>' | '/'));
        };
        let Some((_, tail)) = cursor.split_once(marker) else {
            return false;
        };
        cursor = tail;
    }
    false
}
