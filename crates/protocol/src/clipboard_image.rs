//! Image clipboard upload types shared by publishers and transport consumers.
use std::{error, fmt, path::Path};
use uuid::Uuid;
#[cfg(feature = "json")]
pub mod remote;

pub const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_PATH_BYTES: usize = 4096;
pub const DIRECTORY: &str = "clipboard-images";
const NAME_PREFIX: &str = "soda-image-";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageError {
    Format,
    Content,
    Limit,
    Path,
}
impl fmt::Display for ImageError {
    fn fmt(&self, format: &mut fmt::Formatter<'_>) -> fmt::Result {
        format.write_str(match self {
            Self::Format => "unsupported clipboard image format",
            Self::Content => "clipboard image bytes do not match the declared format",
            Self::Limit => "clipboard image exceeds the byte limit",
            Self::Path => "clipboard image path cannot be pasted",
        })
    }
}
impl error::Error for ImageError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Gif,
    Webp,
}
impl Format {
    pub fn from_content_type(content_type: &str) -> Result<Self, ImageError> {
        match content_type {
            "image/png" => Ok(Self::Png),
            "image/jpeg" => Ok(Self::Jpeg),
            "image/gif" => Ok(Self::Gif),
            "image/webp" => Ok(Self::Webp),
            _ => Err(ImageError::Format),
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::Webp => "webp",
        }
    }

    pub fn verify(self, bytes: &[u8]) -> Result<(), ImageError> {
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(ImageError::Limit);
        }
        let supported = match self {
            Self::Png => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            Self::Jpeg => bytes.starts_with(b"\xff\xd8\xff"),
            Self::Gif => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
            Self::Webp => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        };
        supported.then_some(()).ok_or(ImageError::Content)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageName {
    id: Uuid,
    format: Format,
}
impl ImageName {
    pub fn new(id: Uuid, format: Format) -> Result<Self, ImageError> {
        if id.is_nil() {
            return Err(ImageError::Path);
        }
        Ok(Self { id, format })
    }

    pub fn parse(basename: &str) -> Option<Self> {
        let (id, extension) = basename.strip_prefix(NAME_PREFIX)?.split_once('.')?;
        let parsed = Uuid::parse_str(id).ok()?;
        if parsed.as_hyphenated().to_string() != id {
            return None;
        }
        let format = match extension {
            "png" => Format::Png,
            "jpg" => Format::Jpeg,
            "gif" => Format::Gif,
            "webp" => Format::Webp,
            _ => return None,
        };
        Self::new(parsed, format).ok()
    }

    pub fn in_directory(self, directory: &Path) -> Result<String, ImageError> {
        if !directory.is_absolute() {
            return Err(ImageError::Path);
        }
        let path = directory.join(self.to_string());
        let path = path.to_str().ok_or(ImageError::Path)?;
        if path.len() > MAX_PATH_BYTES || path.chars().any(char::is_control) {
            return Err(ImageError::Path);
        }
        Ok(path.into())
    }
}
impl fmt::Display for ImageName {
    fn fmt(&self, format: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            format,
            "{NAME_PREFIX}{}.{}",
            self.id,
            self.format.extension()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_type_requires_the_matching_complete_signature() {
        let cases: [(&str, &[u8], &str); 5] = [
            ("image/png", b"\x89PNG\r\n\x1a\n", "png"),
            ("image/jpeg", b"\xff\xd8\xff", "jpg"),
            ("image/gif", b"GIF87a", "gif"),
            ("image/gif", b"GIF89a", "gif"),
            ("image/webp", b"RIFF\x00\x00\x00\x00WEBP", "webp"),
        ];
        for (content_type, header, extension) in cases {
            let format = Format::from_content_type(content_type).unwrap();
            assert_eq!(format.extension(), extension);
            assert_eq!(format.verify(header), Ok(()));
            assert_eq!(
                format.verify(&header[..header.len() - 1]),
                Err(ImageError::Content)
            );
            assert_eq!(format.verify(b"<svg>"), Err(ImageError::Content));
        }
        assert_eq!(
            Format::from_content_type("image/svg+xml"),
            Err(ImageError::Format)
        );
        assert_eq!(
            Format::from_content_type("image/png;foo=bar"),
            Err(ImageError::Format)
        );
        assert_eq!(Format::Gif.verify(b"GIF88a"), Err(ImageError::Content));
        assert_eq!(
            Format::Webp.verify(b"RIFF0000WAVE"),
            Err(ImageError::Content)
        );
    }

    #[test]
    fn accepts_the_exact_byte_limit_and_rejects_any_larger_body() {
        let mut full = vec![0; MAX_IMAGE_BYTES];
        full[..3].copy_from_slice(b"\xff\xd8\xff");
        assert_eq!(Format::Jpeg.verify(&full), Ok(()));
        full.push(0);
        assert_eq!(Format::Jpeg.verify(&full), Err(ImageError::Limit));
    }

    #[test]
    fn generated_names_are_literal_canonical_nonnil_ids() {
        let id = Uuid::parse_str("81a95691-7212-4c99-bd44-bff56b611c01").unwrap();
        let name = ImageName::new(id, Format::Jpeg).unwrap();
        let text = name.to_string();
        assert_eq!(text, "soda-image-81a95691-7212-4c99-bd44-bff56b611c01.jpg");
        assert_eq!(ImageName::parse(&text), Some(name));
        for invalid in [
            format!("../{text}"),
            format!("{text}.bak"),
            text.to_uppercase(),
            "soda-image-00000000-0000-0000-0000-000000000000.jpg".into(),
            "soda-image-81a9569172124c99bd44bff56b611c01.jpg".into(),
            text.replace(".jpg", ".jpeg"),
        ] {
            assert_eq!(ImageName::parse(&invalid), None);
        }
    }

    #[cfg(unix)]
    #[test]
    fn path_must_be_an_absolute_control_free_utf8_sequence() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        let id = Uuid::parse_str("81a95691-7212-4c99-bd44-bff56b611c01").unwrap();
        let name = ImageName::new(id, Format::Png).unwrap();
        let directory = Path::new("/tmp/操舵室 の状態/clipboard-images");
        assert_eq!(
            name.in_directory(directory).unwrap(),
            format!("{}/{name}", directory.display())
        );
        for invalid in [
            Path::new("clipboard-images"),
            Path::new("/tmp/cwd\n"),
            Path::new("/tmp/control\u{85}"),
            Path::new(OsStr::from_bytes(b"/tmp/\xff")),
            Path::new("/").join("あ".repeat(1400)).as_path(),
        ] {
            assert_eq!(name.in_directory(invalid), Err(ImageError::Path));
        }
    }
}
