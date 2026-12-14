//! Bounded custom portrait material import, validation, and atomic private storage.
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Cursor, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

pub const MAX_MATERIAL_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_SIDE: u32 = 4096;
pub const MAX_PIXELS: u32 = 16 * 1024 * 1024;
pub const MAX_MATERIALS: usize = 64;
pub const MAX_LABEL_CHARS: usize = 64;
const INDEX_SCHEMA: u8 = 1;
const INDEX_FILE: &str = "index.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MaterialFormat {
    Png,
    Jpeg,
    Webp,
    Gif,
}

impl MaterialFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Location,
    InvalidId,
    InvalidLabel,
    NotRegularFile,
    Empty,
    TooLarge,
    UnsupportedFormat,
    CorruptImage,
    Dimensions,
    TooManyMaterials,
    NotFound,
    CorruptIndex,
    Io(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Location => write!(f, "could not locate material storage directory"),
            Self::InvalidId => write!(f, "invalid material identifier"),
            Self::InvalidLabel => write!(f, "invalid material label"),
            Self::NotRegularFile => write!(
                f,
                "source path must be a regular file (not a symlink or directory)"
            ),
            Self::Empty => write!(f, "material file is empty"),
            Self::TooLarge => write!(f, "material file exceeds 8 MiB limit"),
            Self::UnsupportedFormat => write!(
                f,
                "unsupported image format (expected PNG, JPEG, WebP, or GIF)"
            ),
            Self::CorruptImage => write!(f, "image header is corrupted"),
            Self::Dimensions => write!(
                f,
                "image dimensions exceed limits (max 4096px/side, 16,777,216 pixels)"
            ),
            Self::TooManyMaterials => write!(f, "maximum number of stored materials reached"),
            Self::NotFound => write!(f, "material not found"),
            Self::CorruptIndex => write!(f, "material index is invalid"),
            Self::Io(msg) => write!(f, "material I/O error: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(value: io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

/// Validate a material identifier: 1..=64 ASCII lowercase alphanumeric, `-`, or `_` (no path traversal).
pub fn is_valid_material_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.contains("..")
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

fn sanitize_label(label: Option<&str>, source: &Path) -> Result<String, Error> {
    let raw = match label {
        Some(text) => text.trim().to_owned(),
        None => source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("material")
            .trim()
            .to_owned(),
    };
    if raw.is_empty() || raw.chars().any(|c| c.is_control()) {
        return Err(Error::InvalidLabel);
    }
    let trimmed: String = raw.chars().take(MAX_LABEL_CHARS).collect();
    if trimmed.is_empty() {
        return Err(Error::InvalidLabel);
    }
    Ok(trimmed)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialMeta {
    pub id: String,
    pub label: String,
    pub format: MaterialFormat,
    pub filename: String,
    pub bytes: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MaterialIndex {
    schema: u8,
    materials: Vec<MaterialMeta>,
}

impl Default for MaterialIndex {
    fn default() -> Self {
        Self {
            schema: INDEX_SCHEMA,
            materials: Vec::new(),
        }
    }
}

/// Detect format by magic bytes and validate PNG IHDR dimensions.
pub fn detect_and_validate(bytes: &[u8]) -> Result<(MaterialFormat, Option<(u32, u32)>), Error> {
    if bytes.is_empty() {
        return Err(Error::Empty);
    }
    if bytes.len() > MAX_MATERIAL_BYTES {
        return Err(Error::TooLarge);
    }
    if bytes.len() >= 8 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" {
        let decoder = png::Decoder::new(Cursor::new(bytes));
        let reader = decoder.read_info().map_err(|_| Error::CorruptImage)?;
        let info = reader.info();
        let (w, h) = (info.width, info.height);
        if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE || w.saturating_mul(h) > MAX_PIXELS {
            return Err(Error::Dimensions);
        }
        return Ok((MaterialFormat::Png, Some((w, h))));
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Ok((MaterialFormat::Jpeg, None));
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Ok((MaterialFormat::Webp, None));
    }
    if bytes.len() >= 6 && (&bytes[..6] == b"GIF87a" || &bytes[..6] == b"GIF89a") {
        return Ok((MaterialFormat::Gif, None));
    }
    Err(Error::UnsupportedFormat)
}

#[derive(Clone, Debug)]
pub struct MaterialStore {
    root: PathBuf,
}

impl MaterialStore {
    pub fn for_current_user() -> Result<Self, Error> {
        let data = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join(".local").join("share"))
            })
            .ok_or(Error::Location)?;
        Ok(Self {
            root: data.join("sodashitsu").join("materials"),
        })
    }

    pub fn at(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn ensure_private_root(&self) -> Result<(), Error> {
        if let Some(parent) = self.root.parent() {
            fs::create_dir_all(parent)?;
        }
        if !self.root.exists() {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&self.root)?;
        } else {
            let meta = fs::symlink_metadata(&self.root)?;
            if !meta.file_type().is_dir() {
                return Err(Error::Io("materials root is not a directory".to_owned()));
            }
            fs::set_permissions(&self.root, fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }

    fn read_index(&self) -> Result<MaterialIndex, Error> {
        let path = self.root.join(INDEX_FILE);
        if !path.exists() {
            return Ok(MaterialIndex::default());
        }
        let raw = fs::read(&path)?;
        let index: MaterialIndex = serde_json::from_slice(&raw).map_err(|_| Error::CorruptIndex)?;
        if index.schema != INDEX_SCHEMA {
            return Err(Error::CorruptIndex);
        }
        for item in &index.materials {
            if !is_valid_material_id(&item.id)
                || item.filename.contains('/')
                || item.filename.contains('\\')
                || item.filename.contains("..")
            {
                return Err(Error::CorruptIndex);
            }
        }
        Ok(index)
    }

    fn write_atomic_private(&self, target: &Path, bytes: &[u8]) -> Result<(), Error> {
        let tmp_name = format!(
            ".tmp-{}-{}",
            std::process::id(),
            sodashitsu_domain::new_id()
                .map_err(|_| Error::Io("failed to allocate temp id".to_owned()))?
        );
        let tmp_path = self.root.join(tmp_name);
        let write_result = (|| -> io::Result<()> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&tmp_path)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            fs::rename(&tmp_path, target)?;
            Ok(())
        })();
        if write_result.is_err() {
            let _ = fs::remove_file(&tmp_path);
        }
        write_result?;
        Ok(())
    }

    fn write_index(&self, index: &MaterialIndex) -> Result<(), Error> {
        let mut raw = serde_json::to_vec_pretty(index)
            .map_err(|e| Error::Io(format!("serialize index: {e}")))?;
        raw.push(b'\n');
        self.write_atomic_private(&self.root.join(INDEX_FILE), &raw)
    }

    pub fn list(&self) -> Result<Vec<MaterialMeta>, Error> {
        Ok(self.read_index()?.materials)
    }

    pub fn import(&self, source_path: &Path, label: Option<&str>) -> Result<MaterialMeta, Error> {
        let meta = fs::symlink_metadata(source_path).map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                Error::NotFound
            } else {
                Error::Io(e.to_string())
            }
        })?;
        if !meta.file_type().is_file() {
            return Err(Error::NotRegularFile);
        }
        if meta.len() == 0 {
            return Err(Error::Empty);
        }
        if meta.len() > MAX_MATERIAL_BYTES as u64 {
            return Err(Error::TooLarge);
        }

        let file = File::open(source_path)?;
        let mut bytes = Vec::with_capacity(meta.len().min(MAX_MATERIAL_BYTES as u64) as usize);
        file.take((MAX_MATERIAL_BYTES + 1) as u64)
            .read_to_end(&mut bytes)?;
        let (format, dims) = detect_and_validate(&bytes)?;
        let clean_label = sanitize_label(label, source_path)?;

        self.ensure_private_root()?;
        let mut index = self.read_index()?;
        if index.materials.len() >= MAX_MATERIALS {
            return Err(Error::TooManyMaterials);
        }

        let id = sodashitsu_domain::new_id()
            .map_err(|_| Error::Io("failed to allocate material UUID".to_owned()))?
            .to_string();
        let filename = format!("{id}.{}", format.extension());
        let dest = self.root.join(&filename);
        self.write_atomic_private(&dest, &bytes)?;

        let entry = MaterialMeta {
            id,
            label: clean_label,
            format,
            filename,
            bytes: bytes.len(),
            width: dims.map(|(w, _)| w),
            height: dims.map(|(_, h)| h),
        };
        index.materials.push(entry.clone());
        if let Err(err) = self.write_index(&index) {
            let _ = fs::remove_file(&dest);
            return Err(err);
        }
        Ok(entry)
    }

    pub fn load(&self, id: &str) -> Result<(MaterialMeta, Vec<u8>), Error> {
        if !is_valid_material_id(id) {
            return Err(Error::InvalidId);
        }
        let index = self.read_index()?;
        let entry = index
            .materials
            .into_iter()
            .find(|m| m.id == id)
            .ok_or(Error::NotFound)?;
        let path = self.root.join(&entry.filename);
        let meta = fs::symlink_metadata(&path).map_err(|_| Error::NotFound)?;
        if !meta.file_type().is_file() || meta.len() > MAX_MATERIAL_BYTES as u64 {
            return Err(Error::CorruptImage);
        }
        let bytes = fs::read(&path)?;
        detect_and_validate(&bytes)?;
        Ok((entry, bytes))
    }

    pub fn remove(&self, id: &str) -> Result<MaterialMeta, Error> {
        if !is_valid_material_id(id) {
            return Err(Error::InvalidId);
        }
        let mut index = self.read_index()?;
        let pos = index
            .materials
            .iter()
            .position(|m| m.id == id)
            .ok_or(Error::NotFound)?;
        let removed = index.materials.remove(pos);
        self.write_index(&index)?;
        let _ = fs::remove_file(self.root.join(&removed.filename));
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screenshot::{Pixels, encode_png};
    use std::os::unix::fs::symlink;

    fn sample_png(w: u32, h: u32) -> Vec<u8> {
        let rgba = vec![200u8; (w * h * 4) as usize];
        encode_png(Pixels {
            width: w,
            height: h,
            stride: (w * 4) as usize,
            channels: 4,
            bytes: &rgba,
        })
        .unwrap()
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "soda-materials-test-{name}-{}-{}",
            std::process::id(),
            sodashitsu_domain::new_id().unwrap()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn imports_valid_formats_and_preserves_index_on_rejections() {
        let work = temp_dir("formats");
        let store = MaterialStore::at(work.join("store"));

        // 1. Valid PNG
        let png_path = work.join("captain.png");
        let png_bytes = sample_png(32, 24);
        fs::write(&png_path, &png_bytes).unwrap();
        let meta = store.import(&png_path, Some("カスタム船長")).unwrap();
        assert_eq!(meta.format, MaterialFormat::Png);
        assert_eq!((meta.width, meta.height), (Some(32), Some(24)));
        assert_eq!(meta.label, "カスタム船長");
        let file_mode = fs::metadata(store.root().join(&meta.filename))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(file_mode, 0o600);
        let dir_mode = fs::metadata(store.root()).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700);

        // Snapshot index.json before error cases
        let index_before = fs::read(store.root().join(INDEX_FILE)).unwrap();

        // 2. Reject empty, unsupported, corrupt PNG, oversized, symlink, invalid ID
        let empty = work.join("empty.png");
        fs::write(&empty, b"").unwrap();
        assert_eq!(store.import(&empty, None), Err(Error::Empty));

        let fake = work.join("fake.png");
        fs::write(&fake, b"not an image at all").unwrap();
        assert_eq!(store.import(&fake, None), Err(Error::UnsupportedFormat));

        let corrupt_png = work.join("corrupt.png");
        fs::write(&corrupt_png, b"\x89PNG\r\n\x1a\nBADDATA").unwrap();
        assert_eq!(store.import(&corrupt_png, None), Err(Error::CorruptImage));

        let big = work.join("big.png");
        fs::write(&big, vec![0u8; MAX_MATERIAL_BYTES + 1]).unwrap();
        assert_eq!(store.import(&big, None), Err(Error::TooLarge));

        let link = work.join("link.png");
        symlink(&png_path, &link).unwrap();
        assert_eq!(store.import(&link, None), Err(Error::NotRegularFile));

        assert_eq!(store.load("../escape"), Err(Error::InvalidId));
        assert_eq!(store.load("nonexistent-id"), Err(Error::NotFound));

        // index.json must remain byte-identical after all rejections
        assert_eq!(
            fs::read(store.root().join(INDEX_FILE)).unwrap(),
            index_before
        );

        // 3. Valid JPEG, WebP, GIF magic
        let jpg = work.join("a.jpg");
        fs::write(&jpg, b"\xFF\xD8\xFF\xE0dummy").unwrap();
        assert_eq!(
            store.import(&jpg, None).unwrap().format,
            MaterialFormat::Jpeg
        );

        let webp = work.join("a.webp");
        fs::write(&webp, b"RIFF\x10\x00\x00\x00WEBPVP8 ").unwrap();
        assert_eq!(
            store.import(&webp, None).unwrap().format,
            MaterialFormat::Webp
        );

        let gif = work.join("a.gif");
        fs::write(&gif, b"GIF89a\x01\x00\x01\x00").unwrap();
        assert_eq!(
            store.import(&gif, None).unwrap().format,
            MaterialFormat::Gif
        );

        // 4. Load & remove
        let (loaded_meta, loaded_bytes) = store.load(&meta.id).unwrap();
        assert_eq!(loaded_meta.id, meta.id);
        assert_eq!(loaded_bytes, png_bytes);
        assert_eq!(store.list().unwrap().len(), 4);

        let removed = store.remove(&meta.id).unwrap();
        assert_eq!(removed.id, meta.id);
        assert_eq!(store.load(&meta.id), Err(Error::NotFound));
        assert!(!store.root().join(&meta.filename).exists());

        let _ = fs::remove_dir_all(&work);
    }
}
