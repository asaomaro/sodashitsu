use std::io::Cursor;
use std::sync::{Arc, Weak};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

pub(super) const MAX_PNG_BYTES: usize = 48_000;
const MAX_PNG_SIDE: u32 = 1024;
const MAX_PNG_PIXELS: u32 = 64_000;
const MAX_PNG_OUTPUT: usize = MAX_PNG_PIXELS as usize * 8;
const MAX_PLACEMENT_CELLS: usize = 1024;
const MAX_IMAGES: usize = 8;

/// A validated PNG shared by the cells of a single placement.
#[derive(Debug, PartialEq, Eq)]
pub struct InlineImage {
    pub id: u64,
    pub cols: usize,
    pub rows: usize,
    pub base64: String,
    pub kitty_id: Option<u32>,
}

/// One cell's image content at a coordinate in the original placement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineImageTile {
    pub image: Arc<InlineImage>,
    pub x: usize,
    pub y: usize,
}

#[derive(Default)]
pub(super) struct InlineImages {
    images: Vec<Weak<InlineImage>>,
    last_id: u64,
}

impl InlineImages {
    pub(super) fn admit_slot(&mut self) -> bool {
        self.images.retain(|image| image.strong_count() != 0);
        self.images.len() < MAX_IMAGES
    }

    pub(super) fn has_live(&self) -> bool {
        self.images.iter().any(|image| image.strong_count() != 0)
    }

    pub(super) fn insert_png(&mut self, png: &[u8], cols: usize, rows: usize) -> Option<Arc<InlineImage>> {
        self.insert_png_with_id(png, cols, rows, None)
    }

    pub(super) fn insert_png_with_id(
        &mut self,
        png: &[u8],
        cols: usize,
        rows: usize,
        kitty_id: Option<u32>,
    ) -> Option<Arc<InlineImage>> {
        let id = self.last_id.checked_add(1)?;
        let image = Arc::new(InlineImage {
            id,
            cols,
            rows,
            base64: STANDARD.encode(png),
            kitty_id,
        });
        self.last_id = id;
        self.images.push(Arc::downgrade(&image));
        Some(image)
    }

    pub(super) fn insert(&mut self, fields: &[&[u8]]) -> Option<Arc<InlineImage>> {
        let mut fields = fields.iter().copied();
        let first = fields.next()?.strip_prefix(b"File=")?;
        let mut size = None;
        let mut cols = None;
        let mut rows = None;
        let mut inline = false;
        let mut stretch = false;
        let mut encoded = None;

        let id = self.last_id.checked_add(1)?;
        let fields = std::iter::once(first).chain(fields);
        let mut fields = fields.peekable();
        while let Some(field) = fields.next() {
            let mut field_and_data = field.splitn(2, |byte| *byte == b':');
            let field = field_and_data.next()?;
            if let Some(data) = field_and_data.next() {
                if fields.peek().is_some() {
                    return None;
                }
                encoded = Some(data);
            }
            let mut pair = field.splitn(2, |byte| *byte == b'=');
            let key = pair.next()?;
            let value = pair.next()?;
            match key {
                b"inline" if !inline && value == b"1" => inline = true,
                b"preserveAspectRatio" if !stretch && value == b"0" => stretch = true,
                b"size" if size.is_none() => size = Some(decimal(value)?),
                b"width" if cols.is_none() => cols = Some(decimal(value)?),
                b"height" if rows.is_none() => rows = Some(decimal(value)?),
                _ => return None,
            }
        }

        let (size, cols, rows, encoded) = (size?, cols?, rows?, encoded?);
        if !inline
            || !stretch
            || size > MAX_PNG_BYTES
            || cols.checked_mul(rows)? > MAX_PLACEMENT_CELLS
            || encoded.len() != size.div_ceil(3) * 4
        {
            return None;
        }
        let png = STANDARD.decode(encoded).ok()?;
        if png.len() != size {
            return None;
        }
        let (clean, _, _) = validate_and_strip_png(&png)?;
        let base64 = STANDARD.encode(clean);
        let image = Arc::new(InlineImage {
            id,
            cols,
            rows,
            base64,
            kitty_id: None,
        });
        self.last_id = id;
        self.images.push(Arc::downgrade(&image));
        Some(image)
    }
}

/// Keep the validated pixel data, palette and alpha, without untrusted compressed metadata.
fn strip_metadata(bytes: &[u8]) -> Option<Vec<u8>> {
    let (signature, mut chunks) = bytes.split_at_checked(8)?;
    let mut clean = Vec::with_capacity(bytes.len());
    clean.extend_from_slice(signature);
    while !chunks.is_empty() {
        let length = u32::from_be_bytes(chunks.get(..4)?.try_into().ok()?) as usize;
        let (chunk, rest) = chunks.split_at_checked(length.checked_add(12)?)?;
        if matches!(
            &chunk[4..8],
            b"IHDR" | b"PLTE" | b"IDAT" | b"tRNS" | b"IEND"
        ) {
            clean.extend_from_slice(chunk);
        }
        chunks = rest;
    }
    Some(clean)
}

fn decimal(bytes: &[u8]) -> Option<usize> {
    if bytes.is_empty() || bytes[0] == b'0' || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

pub(super) fn validate_and_strip_png(bytes: &[u8]) -> Option<(Vec<u8>, usize, usize)> {
    if bytes.is_empty() || bytes.len() > MAX_PNG_BYTES {
        return None;
    }
    let (width, height) = valid_png_dimensions(bytes)?;
    let clean = strip_metadata(bytes)?;
    Some((clean, width, height))
}

fn valid_png_dimensions(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut input = Cursor::new(bytes);
    let (width, height);
    {
        let limits = png::Limits {
            bytes: 2 * 1024 * 1024,
        };
        let mut decoder = png::Decoder::new_with_limits(&mut input, limits);
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        let header = decoder.read_header_info().ok()?;
        if header.width == 0
            || header.height == 0
            || header.width > MAX_PNG_SIDE
            || header.height > MAX_PNG_SIDE
            || header.width.checked_mul(header.height)? > MAX_PNG_PIXELS
        {
            return None;
        }
        width = header.width as usize;
        height = header.height as usize;
        let mut reader = decoder.read_info().ok()?;
        if reader.info().animation_control.is_some() {
            return None;
        }
        let output_bytes = reader.output_buffer_size()?;
        if output_bytes > MAX_PNG_OUTPUT {
            return None;
        }
        let mut output = vec![0; output_bytes];
        if reader.next_frame(&mut output).is_err()
            || reader.finish().is_err()
            || reader.info().animation_control.is_some()
        {
            return None;
        }
    }
    if input.position() != bytes.len() as u64 {
        return None;
    }
    Some((width, height))
}
