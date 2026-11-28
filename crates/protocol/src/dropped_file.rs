//! Current local file upload envelope and managed storage names.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::path::Path;
use uuid::Uuid;

#[cfg(feature = "json")]
pub mod remote;

pub const DIRECTORY: &str = "dropped-files";
const PREFIX: &str = "soda-drop-";
pub const RECORD: &str = ".soda-drop";
pub const MAX_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_NAME_BYTES: usize = 200;
const MAX_INPUT_NAME_BYTES: usize = 512;
const MAX_ABSOLUTE_PATH_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    Name,
    Length,
    Limit,
    Directory,
    Path,
}

pub fn declared_length(value: &str) -> Result<u64, Invalid> {
    if value.is_empty()
        || value.len() > 20
        || value.len() > 1 && value.starts_with('0')
        || !value.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(Invalid::Length);
    }
    let bytes: u64 = value.parse().map_err(|_| Invalid::Limit)?;
    if bytes > MAX_BYTES {
        return Err(Invalid::Limit);
    }
    Ok(bytes)
}

#[derive(Debug, PartialEq, Eq)]
pub struct FileName(String);

impl FileName {
    pub fn from_header(value: &str) -> Result<Self, Invalid> {
        if value.len() > MAX_INPUT_NAME_BYTES.div_ceil(3) * 4 {
            return Err(Invalid::Name);
        }
        let bytes = URL_SAFE_NO_PAD.decode(value).map_err(|_| Invalid::Name)?;
        if bytes.len() > MAX_INPUT_NAME_BYTES || URL_SAFE_NO_PAD.encode(&bytes) != value {
            return Err(Invalid::Name);
        }
        let name = std::str::from_utf8(&bytes).map_err(|_| Invalid::Name)?;
        Ok(Self::normalized(name))
    }

    /// An internal ownership record must contain the already normalized name.
    pub fn from_record(value: &str) -> Result<Self, Invalid> {
        if value.len() > MAX_NAME_BYTES {
            return Err(Invalid::Name);
        }
        let normalized = Self::normalized(value);
        if normalized.as_str() != value {
            return Err(Invalid::Name);
        }
        Ok(normalized)
    }

    fn normalized(value: &str) -> Self {
        let mut name = String::new();
        for character in value.chars() {
            let character = if character.is_control()
                || matches!(
                    character,
                    '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'
                ) {
                '_'
            } else {
                character
            };
            if name.len() + character.len_utf8() > MAX_NAME_BYTES {
                break;
            }
            name.push(character);
        }
        if name.bytes().all(|byte| byte == b'.') || name == RECORD {
            name = "file".to_owned();
        }
        Self(name)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DropDirectory(Uuid);

impl DropDirectory {
    pub fn new(id: Uuid) -> Result<Self, Invalid> {
        if id.is_nil() {
            return Err(Invalid::Directory);
        }
        Ok(Self(id))
    }
    pub fn parse(value: &str) -> Result<Self, Invalid> {
        let raw = value.strip_prefix(PREFIX).ok_or(Invalid::Directory)?;
        let id = Uuid::parse_str(raw).map_err(|_| Invalid::Directory)?;
        let result = Self::new(id)?;
        if result.name() != value {
            return Err(Invalid::Directory);
        }
        Ok(result)
    }
    pub fn name(self) -> String {
        format!("{PREFIX}{}", self.0)
    }

    pub fn file_path(self, parent: &Path, name: &FileName) -> Result<String, Invalid> {
        if !parent.is_absolute() {
            return Err(Invalid::Path);
        }
        let path = parent.join(self.name()).join(name.as_str());
        let path = path.to_str().ok_or(Invalid::Path)?;
        if path.len() > MAX_ABSOLUTE_PATH_BYTES || path.chars().any(char::is_control) {
            return Err(Invalid::Path);
        }
        Ok(path.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(value: &str) -> String {
        URL_SAFE_NO_PAD.encode(value.as_bytes())
    }

    #[test]
    fn exact_decimal_ranges_keep_empty_files_and_bound_large_ones() {
        assert_eq!(declared_length("0"), Ok(0));
        assert_eq!(declared_length("268435456"), Ok(MAX_BYTES));
        assert_eq!(declared_length("268435457"), Err(Invalid::Limit));
        assert_eq!(declared_length("18446744073709551616"), Err(Invalid::Limit));
        for value in ["", " 0", "+1", "-1", "00", "1 ", "1,1", "1e3"] {
            assert_eq!(declared_length(value), Err(Invalid::Length));
        }
    }

    #[test]
    fn wire_names_retain_literals_but_never_create_paths_or_internal_records() {
        for (input, expected) in [
            ("文書 'example'.pdf", "文書 'example'.pdf"),
            ("../企画\\data?.pdf", ".._企画_data_.pdf"),
            ("a\x1b\n\u{85}b", "a___b"),
            ("", "file"),
            ("...", "file"),
            (RECORD, "file"),
        ] {
            let name = FileName::from_header(&header(input)).unwrap();
            assert_eq!(name.as_str(), expected);
            assert_eq!(FileName::from_record(expected), Ok(name));
        }
        let long = FileName::from_header(&header(&"あ".repeat(100))).unwrap();
        assert_eq!(long.as_str(), "あ".repeat(66));
        assert_eq!(FileName::from_record("a/b"), Err(Invalid::Name));
        assert_eq!(FileName::from_record(RECORD), Err(Invalid::Name));
        for invalid in ["YQ==", "YR", "YQ\n", "/w", "_w", "%%%"] {
            assert_eq!(FileName::from_header(invalid), Err(Invalid::Name));
        }
    }

    #[test]
    fn only_exact_managed_names_and_safe_absolute_output_are_accepted() {
        let id = Uuid::from_u128(0x123456789012345678901234567890ab);
        let record = DropDirectory::new(id).unwrap();
        let name = record.name();
        assert_eq!(DropDirectory::parse(&name), Ok(record));
        assert_eq!(DropDirectory::new(Uuid::nil()), Err(Invalid::Directory));
        assert_eq!(
            DropDirectory::parse(&name.to_uppercase()),
            Err(Invalid::Directory)
        );
        assert_eq!(
            DropDirectory::parse(&format!("{name}/x")),
            Err(Invalid::Directory)
        );
        assert_eq!(DropDirectory::parse("manual"), Err(Invalid::Directory));
        let file = FileName::from_record("メモ.txt").unwrap();
        let output = record
            .file_path(Path::new("/state/dropped-files"), &file)
            .unwrap();
        assert!(output.ends_with(&format!("{name}/メモ.txt")));
        assert_eq!(
            record.file_path(Path::new("relative"), &file),
            Err(Invalid::Path)
        );
        assert_eq!(
            record.file_path(Path::new("/state\n"), &file),
            Err(Invalid::Path)
        );
    }
}
