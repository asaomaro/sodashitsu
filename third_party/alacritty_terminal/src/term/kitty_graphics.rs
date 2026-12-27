use std::collections::VecDeque;
use std::io::{self, Write};
use std::time::{Duration, Instant};

use base64::{
    Engine,
    engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig},
};

use super::inline_image::{MAX_PNG_BYTES, validate_and_strip_png};

const KITTY_BASE64: GeneralPurpose = GeneralPurpose::new(
    &base64::alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_allow_trailing_bits(true),
);

const MAX_STORED_IMAGES: usize = 8;

#[derive(Default)]
pub(super) struct KittyGraphics {
    apc: Option<KittyApc>,
    transfer: Option<KittyTransfer>,
    stored: VecDeque<StoredImage>,
}

struct KittyApc {
    header: Vec<u8>,
    body: Vec<u8>,
    in_body: bool,
    deadline: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KittyFormat {
    Rgba,
    Rgb,
    Png,
}

struct KittyTransfer {
    format: KittyFormat,
    display: bool,
    id: Option<u32>,
    width: Option<usize>,
    height: Option<usize>,
    cols: Option<usize>,
    rows: Option<usize>,
    move_cursor: bool,
    quiet_level: u8,
    raw: Vec<u8>,
    commands: usize,
    deadline: Instant,
}

struct StoredImage {
    id: u32,
    png: Vec<u8>,
    width: usize,
    height: usize,
    default_cols: Option<usize>,
    default_rows: Option<usize>,
}

pub(super) struct CompletedImage {
    pub png: Vec<u8>,
    pub cols: usize,
    pub rows: usize,
}

pub(super) struct KittyDisplay {
    pub image: CompletedImage,
    pub move_cursor: bool,
    pub kitty_id: Option<u32>,
    pub response: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum KittyDelete {
    All,
    ById(u32),
}

pub(super) enum KittyOutcome {
    None,
    Display(KittyDisplay),
    Delete(KittyDelete),
    Response(String),
}

impl KittyGraphics {
    pub fn pending(&self) -> bool {
        self.apc.is_some() || self.transfer.is_some()
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.apc
            .as_ref()
            .map(|a| a.deadline)
            .into_iter()
            .chain(self.transfer.as_ref().map(|t| t.deadline))
            .min()
    }

    pub fn expire(&mut self, now: Instant) {
        if self.deadline().is_some_and(|d| d <= now) {
            self.cancel();
        }
    }

    pub fn cancel(&mut self) {
        self.apc = None;
        self.transfer = None;
    }

    pub fn reset_stored(&mut self) {
        self.stored.clear();
    }

    pub fn start(&mut self) {
        let now = Instant::now();
        self.expire(now);
        self.apc = Some(KittyApc {
            header: Vec::with_capacity(256),
            body: Vec::with_capacity(4096),
            in_body: false,
            deadline: now + Duration::from_secs(10),
        });
    }

    pub fn put(&mut self, byte: u8) {
        let Some(a) = self.apc.as_mut() else { return };
        if !a.in_body && byte == b';' {
            a.in_body = true;
            return;
        }
        let (buffer, limit) = if a.in_body {
            (&mut a.body, 4096)
        } else {
            (&mut a.header, 256)
        };
        if buffer.len() == limit {
            self.cancel();
        } else {
            buffer.push(byte);
        }
    }

    pub fn end(&mut self, cell: Option<(u16, u16)>) -> KittyOutcome {
        self.expire(Instant::now());
        let Some(a) = self.apc.take() else {
            return KittyOutcome::None;
        };
        match self.accept(a, cell) {
            Ok(outcome) => outcome,
            Err(clear_transfer) => {
                if clear_transfer {
                    self.transfer = None;
                }
                KittyOutcome::None
            }
        }
    }

    fn store_image(&mut self, image: StoredImage) {
        if let Some(pos) = self.stored.iter().position(|item| item.id == image.id) {
            self.stored.remove(pos);
        } else if self.stored.len() >= MAX_STORED_IMAGES {
            self.stored.pop_front();
        }
        self.stored.push_back(image);
    }

    fn resolve_placement(
        width: usize,
        height: usize,
        cols: Option<usize>,
        rows: Option<usize>,
        cell: Option<(u16, u16)>,
    ) -> Option<(usize, usize)> {
        let (cols, rows) = match (cols, rows) {
            (Some(c), Some(r)) => (c, r),
            (Some(c), None) => {
                let (cw, ch) = cell?;
                if cw == 0 || ch == 0 || width == 0 {
                    return None;
                }
                let r = c
                    .checked_mul(cw as usize)?
                    .checked_mul(height)?
                    .div_ceil(width.checked_mul(ch as usize)?)
                    .max(1);
                (c, r)
            }
            (None, Some(r)) => {
                let (cw, ch) = cell?;
                if cw == 0 || ch == 0 || height == 0 {
                    return None;
                }
                let c = r
                    .checked_mul(ch as usize)?
                    .checked_mul(width)?
                    .div_ceil(height.checked_mul(cw as usize)?)
                    .max(1);
                (c, r)
            }
            (None, None) => {
                let (cw, ch) = cell?;
                if cw == 0 || ch == 0 {
                    return None;
                }
                (width.div_ceil(cw as usize), height.div_ceil(ch as usize))
            }
        };
        if cols == 0 || rows == 0 || cols.checked_mul(rows)? > 1024 {
            return None;
        }
        Some((cols, rows))
    }

    // Err(true) clears any in-flight transfer; Err(false) preserves an in-flight transfer.
    fn accept(&mut self, a: KittyApc, cell: Option<(u16, u16)>) -> Result<KittyOutcome, bool> {
        let mut action = None;
        let mut medium = None;
        let mut format = None;
        let mut width = None;
        let mut height = None;
        let mut cols = None;
        let mut rows = None;
        let mut more = None;
        let mut quiet = None;
        let mut image_id = None;
        let mut cursor_policy = None;
        let mut z_index = None;
        let mut delete_target = None;
        let mut placement_id = None;
        let mut has_unsupported_key = false;

        if !a.header.is_empty() {
            for field in a.header.split(|b| *b == b',') {
                let pos = field.iter().position(|b| *b == b'=').ok_or(true)?;
                let (key, value) = (&field[..pos], &field[pos + 1..]);
                let target = match key {
                    b"a" => &mut action,
                    b"t" => &mut medium,
                    b"f" => &mut format,
                    b"s" => &mut width,
                    b"v" => &mut height,
                    b"c" => &mut cols,
                    b"r" => &mut rows,
                    b"m" => &mut more,
                    b"q" => &mut quiet,
                    b"i" => &mut image_id,
                    b"p" => &mut placement_id,
                    b"C" => &mut cursor_policy,
                    b"z" => &mut z_index,
                    b"d" => &mut delete_target,
                    _ => {
                        has_unsupported_key = true;
                        continue;
                    }
                };
                if target.replace(value).is_some() {
                    return Err(true);
                }
            }
        }
        let _ = placement_id;
        // Kitty Graphics spec: omitted `a=` defaults to `t` (transmit) for a new command.
        if action.is_none() && self.transfer.is_none() {
            action = Some(b"t".as_slice());
        }

        if quiet.is_some_and(|v| !matches!(v, b"0" | b"1" | b"2")) {
            return Err(true);
        }
        let quiet_level = match quiet {
            None | Some(b"0") => 0u8,
            Some(b"1") => 1u8,
            Some(b"2") => 2u8,
            _ => return Err(true),
        };
        let parsed_id = match image_id {
            None => None,
            Some(bytes) => Some(positive_u32(bytes).ok_or(true)?),
        };

        // Handle query (`a=q`) before transfer state mutations so in-flight transfers stay intact.
        if action == Some(b"q") {
            let supported = !has_unsupported_key
                && matches!(medium, None | Some(b"d"))
                && matches!(format, None | Some(b"32") | Some(b"24") | Some(b"100"));
            if supported {
                if quiet_level == 0 {
                    return Ok(KittyOutcome::Response(format_query_response(
                        parsed_id, "OK",
                    )));
                }
                return Ok(KittyOutcome::None);
            } else {
                if quiet_level != 2 {
                    return Ok(KittyOutcome::Response(format_query_response(
                        parsed_id, "ENOTSUP",
                    )));
                }
                return Ok(KittyOutcome::None);
            }
        }

        if has_unsupported_key {
            return Err(true);
        }
        if let Some(z) = z_index {
            signed_i32(z).ok_or(true)?;
        }
        let move_cursor = match cursor_policy {
            None | Some(b"0") => true,
            Some(b"1") => false,
            _ => return Err(true),
        };

        // Handle delete (`a=d`) without clobbering unrelated in-flight transfer.
        if action == Some(b"d") {
            if !a.body.is_empty() {
                return Err(false);
            }
            let target = delete_target.unwrap_or(b"a");
            return match target {
                b"a" => Ok(KittyOutcome::Delete(KittyDelete::All)),
                b"A" => {
                    self.stored.clear();
                    Ok(KittyOutcome::Delete(KittyDelete::All))
                }
                b"i" => {
                    let id = parsed_id.ok_or(false)?;
                    Ok(KittyOutcome::Delete(KittyDelete::ById(id)))
                }
                b"I" => {
                    let id = parsed_id.ok_or(false)?;
                    if let Some(pos) = self.stored.iter().position(|item| item.id == id) {
                        self.stored.remove(pos);
                    }
                    Ok(KittyOutcome::Delete(KittyDelete::ById(id)))
                }
                _ => Err(false),
            };
        }

        // Handle placement of stored image (`a=p`).
        if action == Some(b"p") {
            if !a.body.is_empty() || delete_target.is_some() {
                return Err(false);
            }
            let id = parsed_id.ok_or(false)?;
            let req_cols = match cols {
                None => None,
                Some(b) => Some(number(b).ok_or(false)?),
            };
            let req_rows = match rows {
                None => None,
                Some(b) => Some(number(b).ok_or(false)?),
            };
            let Some(stored) = self.stored.iter().find(|item| item.id == id) else {
                if quiet_level < 2 {
                    return Ok(KittyOutcome::Response(format!(
                        "\x1b_Gi={id};ENOENT:image not found\x1b\\"
                    )));
                }
                return Ok(KittyOutcome::None);
            };
            let (resolved_cols, resolved_rows) = Self::resolve_placement(
                stored.width,
                stored.height,
                req_cols.or(stored.default_cols),
                req_rows.or(stored.default_rows),
                cell,
            )
            .ok_or(false)?;
            let response = (quiet_level == 0).then(|| format!("\x1b_Gi={id};OK\x1b\\"));
            return Ok(KittyOutcome::Display(KittyDisplay {
                image: CompletedImage {
                    png: stored.png.clone(),
                    cols: resolved_cols,
                    rows: resolved_rows,
                },
                move_cursor,
                kitty_id: Some(id),
                response,
            }));
        }

        if delete_target.is_some() {
            return Err(true);
        }

        let more = match more {
            None | Some(b"0") => false,
            Some(b"1") => true,
            _ => return Err(true),
        };
        let raw = if a.body.is_empty() {
            Vec::new()
        } else {
            if a.body.len() % 4 != 0 {
                return Err(true);
            }
            KITTY_BASE64.decode(&a.body).map_err(|_| true)?
        };

        if let Some(act) = action {
            let display = match act {
                b"T" => true,
                b"t" => false,
                _ => return Err(true),
            };
            if !matches!(medium, None | Some(b"d")) {
                return Err(true);
            }
            let fmt = match format {
                None | Some(b"32") => KittyFormat::Rgba,
                Some(b"24") => KittyFormat::Rgb,
                Some(b"100") => KittyFormat::Png,
                _ => return Err(true),
            };
            let parsed_cols = match cols {
                None => None,
                Some(b) => Some(number(b).ok_or(true)?),
            };
            let parsed_rows = match rows {
                None => None,
                Some(b) => Some(number(b).ok_or(true)?),
            };
            if let (Some(c), Some(r)) = (parsed_cols, parsed_rows)
                && c.checked_mul(r).is_none_or(|cells| cells > 1024)
            {
                return Err(true);
            }
            if parsed_cols.is_some_and(|c| c > 1024) || parsed_rows.is_some_and(|r| r > 1024) {
                return Err(true);
            }

            let (parsed_width, parsed_height, initial_cap) = match fmt {
                KittyFormat::Rgba | KittyFormat::Rgb => {
                    let w = number(width.ok_or(true)?).ok_or(true)?;
                    let h = number(height.ok_or(true)?).ok_or(true)?;
                    if w > 1024 || h > 1024 || w.checked_mul(h).is_none_or(|px| px > 64000) {
                        return Err(true);
                    }
                    let bpp = if fmt == KittyFormat::Rgba { 4 } else { 3 };
                    let cap = w
                        .checked_mul(h)
                        .and_then(|px| px.checked_mul(bpp))
                        .ok_or(true)?;
                    (Some(w), Some(h), cap)
                }
                KittyFormat::Png => {
                    let w = match width {
                        None => None,
                        Some(b) => {
                            let val = number(b).ok_or(true)?;
                            if val > 1024 {
                                return Err(true);
                            }
                            Some(val)
                        }
                    };
                    let h = match height {
                        None => None,
                        Some(b) => {
                            let val = number(b).ok_or(true)?;
                            if val > 1024 {
                                return Err(true);
                            }
                            Some(val)
                        }
                    };
                    (w, h, raw.len().min(MAX_PNG_BYTES))
                }
            };

            self.transfer = Some(KittyTransfer {
                format: fmt,
                display,
                id: parsed_id,
                width: parsed_width,
                height: parsed_height,
                cols: parsed_cols,
                rows: parsed_rows,
                move_cursor,
                quiet_level,
                raw: Vec::with_capacity(initial_cap),
                commands: 0,
                deadline: a.deadline,
            });
        } else if medium.is_some()
            || format.is_some()
            || width.is_some()
            || height.is_some()
            || cols.is_some()
            || rows.is_some()
            || image_id.is_some()
            || cursor_policy.is_some()
            || z_index.is_some()
            || !a.header.split(|b| *b == b',').any(|f| f.starts_with(b"m="))
        {
            return Err(true);
        }

        let t = self.transfer.as_mut().ok_or(true)?;
        t.commands += 1;
        let max_bytes = match t.format {
            KittyFormat::Rgba => t
                .width
                .and_then(|w| t.height.and_then(|h| w.checked_mul(h)?.checked_mul(4)))
                .ok_or(true)?,
            KittyFormat::Rgb => t
                .width
                .and_then(|w| t.height.and_then(|h| w.checked_mul(h)?.checked_mul(3)))
                .ok_or(true)?,
            KittyFormat::Png => MAX_PNG_BYTES,
        };
        if t.commands > 1024
            || t.raw
                .len()
                .checked_add(raw.len())
                .is_none_or(|n| n > max_bytes)
        {
            return Err(true);
        }
        t.raw.extend_from_slice(&raw);
        if more {
            return Ok(KittyOutcome::None);
        }

        let t = self.transfer.take().ok_or(true)?;
        let (png, resolved_w, resolved_h) = match t.format {
            KittyFormat::Rgba => {
                let w = t.width.ok_or(true)?;
                let h = t.height.ok_or(true)?;
                let expected = w
                    .checked_mul(h)
                    .and_then(|px| px.checked_mul(4))
                    .ok_or(true)?;
                if t.raw.len() != expected {
                    return Err(true);
                }
                (encode_rgba_png(w, h, &t.raw).ok_or(true)?, w, h)
            }
            KittyFormat::Rgb => {
                let w = t.width.ok_or(true)?;
                let h = t.height.ok_or(true)?;
                let expected = w
                    .checked_mul(h)
                    .and_then(|px| px.checked_mul(3))
                    .ok_or(true)?;
                if t.raw.len() != expected {
                    return Err(true);
                }
                let mut rgba = Vec::with_capacity(
                    w.checked_mul(h)
                        .and_then(|px| px.checked_mul(4))
                        .ok_or(true)?,
                );
                for px in t.raw.chunks_exact(3) {
                    rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
                (encode_rgba_png(w, h, &rgba).ok_or(true)?, w, h)
            }
            KittyFormat::Png => {
                let (clean_png, png_w, png_h) = validate_and_strip_png(&t.raw).ok_or(true)?;
                if t.width.is_some_and(|w| w != png_w) || t.height.is_some_and(|h| h != png_h) {
                    return Err(true);
                }
                (clean_png, png_w, png_h)
            }
        };

        if let Some(id) = t.id {
            self.store_image(StoredImage {
                id,
                png: png.clone(),
                width: resolved_w,
                height: resolved_h,
                default_cols: t.cols,
                default_rows: t.rows,
            });
        }

        let ok_response = if t.quiet_level.max(quiet_level) == 0 {
            t.id.map(|id| format!("\x1b_Gi={id};OK\x1b\\"))
        } else {
            None
        };
        if !t.display {
            return Ok(match ok_response {
                Some(resp) => KittyOutcome::Response(resp),
                None => KittyOutcome::None,
            });
        }

        let (resolved_cols, resolved_rows) =
            Self::resolve_placement(resolved_w, resolved_h, t.cols, t.rows, cell).ok_or(true)?;

        Ok(KittyOutcome::Display(KittyDisplay {
            image: CompletedImage {
                png,
                cols: resolved_cols,
                rows: resolved_rows,
            },
            move_cursor: t.move_cursor,
            kitty_id: t.id,
            response: ok_response,
        }))
    }
}

fn format_query_response(id: Option<u32>, status: &str) -> String {
    match id {
        Some(id) => format!("\x1b_Gi={id};{status}\x1b\\"),
        None => format!("\x1b_G;{status}\x1b\\"),
    }
}

fn number(bytes: &[u8]) -> Option<usize> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let n = std::str::from_utf8(bytes).ok()?.parse().ok()?;
    if n == 0 { None } else { Some(n) }
}

fn positive_u32(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let n: u32 = std::str::from_utf8(bytes).ok()?.parse().ok()?;
    if n == 0 { None } else { Some(n) }
}

fn signed_i32(bytes: &[u8]) -> Option<i32> {
    if bytes.is_empty() {
        return None;
    }
    let digits = bytes.strip_prefix(b"-").unwrap_or(bytes);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

struct Limited(Vec<u8>);
impl Write for Limited {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.0.len() + data.len() > MAX_PNG_BYTES {
            return Err(io::Error::other("PNG limit"));
        }
        self.0.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn encode_rgba_png(width: usize, height: usize, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut output = Limited(Vec::with_capacity(MAX_PNG_BYTES));
    {
        let mut encoder = png::Encoder::new(&mut output, width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        {
            let mut stream = writer.stream_writer_with_size(4096).ok()?;
            for row in rgba.chunks(width * 4) {
                stream.write_all(row).ok()?;
            }
            stream.finish().ok()?;
        }
        writer.finish().ok()?;
    }
    Some(output.0)
}

#[cfg(test)]
mod tests {
    use base64::engine::general_purpose::STANDARD;

    use super::*;

    fn command_with_cell(
        g: &mut KittyGraphics,
        bytes: &[u8],
        cell: Option<(u16, u16)>,
    ) -> KittyOutcome {
        g.start();
        for &byte in bytes {
            g.put(byte);
        }
        g.end(cell)
    }

    fn command(g: &mut KittyGraphics, bytes: &[u8]) -> Option<KittyDisplay> {
        match command_with_cell(g, bytes, Some((8, 16))) {
            KittyOutcome::Display(display) => Some(display),
            _ => None,
        }
    }

    #[test]
    fn chafa_padding_bits_preserve_raw_and_reject_bad_encoding() {
        assert_eq!(
            KITTY_BASE64.decode(b"/w+f7/P=").unwrap(),
            KITTY_BASE64.decode(b"/w+f7/M=").unwrap()
        );
        for bad in [
            &b"/w+f7/P"[..],
            &b"/w+f7/P=="[..],
            &b"/w+f=7/P"[..],
            &b"/w+f7/P "[..],
            &b"/w-f7/P="[..],
        ] {
            assert!(KITTY_BASE64.decode(bad).is_err());
        }
    }

    #[test]
    fn strict_commands_and_recovery() {
        let valid = b"a=T,s=1,v=1,c=1,r=1;/wCAQA==";
        for bad in [
            &b"a=T,s=1,v=1,c=1,r=1;AAAA"[..],
            &b"a=T,s=1,v=1,c=1,r=1;/wCAQ"[..],
            &b"a=T,s=1,v=1,c=1,r=1;/wCAQA=A"[..],
            &b"a=T,s=1,v=1,c=1,r=1,s=1;/wCAQA=="[..],
            &b"a=T,s=0,v=1,c=1,r=1;/wCAQA=="[..],
            &b"a=T,s=1025,v=1,c=1,r=1;/wCAQA=="[..],
            &b"a=T,s=1,v=1,c=1025,r=1;/wCAQA=="[..],
            &b"a=T,t=f,s=1,v=1,c=1,r=1;/wCAQA=="[..],
            &b"a=T,t=t,s=1,v=1,c=1,r=1;/wCAQA=="[..],
            &b"a=T,t=s,s=1,v=1,c=1,r=1;/wCAQA=="[..],
            &b"a=T,o=z,s=1,v=1,c=1,r=1;/wCAQA=="[..],
            &b"m=0;/wCAQA=="[..],
            &b";"[..],
        ] {
            let mut g = KittyGraphics::default();
            assert!(command(&mut g, bad).is_none());
            assert!(g.deadline().is_none());
            assert!(command(&mut g, valid).is_some());
        }
        let mut g = KittyGraphics::default();
        assert!(command(&mut g, b"a=T,s=1,v=1,c=1,r=1,m=1").is_none());
        assert!(g.deadline().is_some());
        assert!(command(&mut g, b"m=1;/wCAQA==").is_none());
        assert!(command(&mut g, b"m=0").is_some());
    }

    #[test]
    fn rgb24_and_png100_auto_size_and_cursor_flag() {
        let mut g = KittyGraphics::default();
        // f=24 RGB 1x1 red pixel [255, 0, 0] -> base64 "/wAA"
        let rgb = command(&mut g, b"a=T,f=24,s=1,v=1,C=1,z=-1;/wAA").unwrap();
        assert!(!rgb.move_cursor);
        assert_eq!((rgb.image.cols, rgb.image.rows), (1, 1));
        let mut reader = png::Decoder::new(std::io::Cursor::new(&rgb.image.png))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(pixels, [255, 0, 0, 255]);

        // f=100 PNG chunked without s/v/c/r -> auto-sized from PNG header (10x20) and cell (8x16) => (2x2)
        let png_bytes = encode_rgba_png(10, 20, &vec![0, 255, 0, 255].repeat(200)).unwrap();
        let b64 = STANDARD.encode(&png_bytes);
        let split = (b64.len() / 2) & !3;
        let first = format!("a=T,f=100,m=1;{}", &b64[..split]);
        let second = format!("m=0;{}", &b64[split..]);
        assert!(command(&mut g, first.as_bytes()).is_none());
        let done = command(&mut g, second.as_bytes()).unwrap();
        assert!(done.move_cursor);
        assert_eq!((done.image.cols, done.image.rows), (2, 2));

        // Omitted c/r rejected when cell metrics are unknown
        let full = format!("a=T,f=100;{b64}");
        assert!(matches!(
            command_with_cell(&mut g, full.as_bytes(), None),
            KittyOutcome::None
        ));
    }

    #[test]
    fn store_put_delete_fifo_and_query_preserve_transfer() {
        let mut g = KittyGraphics::default();
        let png_bytes = encode_rgba_png(1, 1, &[0, 0, 255, 255]).unwrap();
        let b64 = STANDARD.encode(&png_bytes);

        // a=t without c/r succeeds even when cell is None
        let store_cmd = format!("a=t,f=100,i=42;{b64}");
        assert!(matches!(
            command_with_cell(&mut g, store_cmd.as_bytes(), None),
            KittyOutcome::None
        ));

        // a=p displays stored image with explicit c/r
        let placed = command(&mut g, b"a=p,i=42,c=2,r=3,C=1").unwrap();
        assert_eq!(placed.kitty_id, Some(42));
        assert_eq!((placed.image.cols, placed.image.rows), (2, 3));
        assert!(!placed.move_cursor);

        // Lowercase d=i keeps stored data for subsequent a=p
        assert!(matches!(
            command_with_cell(&mut g, b"a=d,d=i,i=42", Some((8, 16))),
            KittyOutcome::Delete(KittyDelete::ById(42))
        ));
        assert!(command(&mut g, b"a=p,i=42,c=1,r=1").is_some());

        // Uppercase d=I removes stored data so subsequent a=p is a no-op
        assert!(matches!(
            command_with_cell(&mut g, b"a=d,d=I,i=42", Some((8, 16))),
            KittyOutcome::Delete(KittyDelete::ById(42))
        ));
        assert!(command(&mut g, b"a=p,i=42,c=1,r=1").is_none());

        // FIFO eviction at MAX_STORED_IMAGES = 8
        for id in 1..=9u32 {
            let cmd = format!("a=t,f=100,i={id};{b64}");
            let _ = command_with_cell(&mut g, cmd.as_bytes(), None);
        }
        assert!(command(&mut g, b"a=p,i=1,c=1,r=1").is_none());
        assert!(command(&mut g, b"a=p,i=2,c=1,r=1").is_some());
        assert!(command(&mut g, b"a=p,i=9,c=1,r=1").is_some());

        // a=q during an in-flight transfer returns OK/ENOTSUP without dropping transfer
        assert!(command(&mut g, b"a=T,s=1,v=1,c=1,r=1,m=1").is_none());
        match command_with_cell(&mut g, b"a=q,i=7,f=100,t=d", Some((8, 16))) {
            KittyOutcome::Response(resp) => assert_eq!(resp, "\x1b_Gi=7;OK\x1b\\"),
            _ => panic!("expected OK response"),
        }
        match command_with_cell(&mut g, b"a=q,i=8,t=f", Some((8, 16))) {
            KittyOutcome::Response(resp) => assert_eq!(resp, "\x1b_Gi=8;ENOTSUP\x1b\\"),
            _ => panic!("expected ENOTSUP response for t=f"),
        }
        match command_with_cell(&mut g, b"a=q,i=9,o=z", Some((8, 16))) {
            KittyOutcome::Response(resp) => assert_eq!(resp, "\x1b_Gi=9;ENOTSUP\x1b\\"),
            _ => panic!("expected ENOTSUP response for o=z"),
        }
        assert!(matches!(
            command_with_cell(&mut g, b"a=q,i=10,q=1,f=32", Some((8, 16))),
            KittyOutcome::None
        ));
        assert!(matches!(
            command_with_cell(&mut g, b"a=q,i=11,q=2,t=f", Some((8, 16))),
            KittyOutcome::None
        ));
        // Original in-flight transfer still completes!
        assert!(command(&mut g, b"m=0;/wCAQA==").is_some());
    }

    #[test]
    fn frame_and_command_budgets_release_and_recover() {
        let mut g = KittyGraphics::default();
        command(&mut g, b"a=T,s=1,v=1,c=1,r=1,m=1;");
        for _ in 0..1023 {
            command(&mut g, b"m=1;");
        }
        assert!(g.deadline().is_some());
        command(&mut g, b"m=0;/wCAQA==");
        assert!(g.deadline().is_none());
        g.start();
        for _ in 0..257 {
            g.put(b'x');
        }
        assert!(g.deadline().is_none());
        g.start();
        g.put(b';');
        for _ in 0..4097 {
            g.put(b'A');
        }
        assert!(g.deadline().is_none());
        assert!(command(&mut g, b"a=T,s=1,v=1,c=1,r=1;/wCAQA==").is_some());
    }

    #[test]
    fn old_deadline_invalidates_open_replacement_and_new_frame_recovers() {
        let mut g = KittyGraphics::default();
        command(&mut g, b"a=T,s=1,v=1,c=1,r=1,m=1");
        let old = g.deadline().unwrap();
        g.start();
        for &b in b"a=T,s=1,v=1,c=1,r=1;" {
            g.put(b);
        }
        g.expire(old);
        for &b in b"/wCAQA==" {
            g.put(b);
        }
        assert!(matches!(g.end(Some((8, 16))), KittyOutcome::None));
        assert!(g.deadline().is_none());
        assert!(command(&mut g, b"a=T,s=1,v=1,c=1,r=1;/wCAQA==").is_some());
    }

    #[test]
    fn png_encoded_budget_rejects_high_entropy() {
        let mut state = 0x12345678u32;
        let raw: Vec<u8> = (0..256000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect();
        assert!(encode_rgba_png(320, 200, &raw).is_none());
    }

    #[test]
    fn maximum_pixels_and_frame_payload_are_admitted() {
        let mut g = KittyGraphics::default();
        command(&mut g, b"a=T,s=256,v=250,c=1,r=1,m=1");
        let raw = vec![0; 256000];
        for chunk in raw.chunks(3072) {
            let encoded = STANDARD.encode(chunk);
            if chunk.len() == 3072 {
                assert_eq!(encoded.len(), 4096);
            }
            let frame = format!("m=1;{encoded}");
            assert!(command(&mut g, frame.as_bytes()).is_none());
            assert!(g.deadline().is_some());
        }
        assert!(command(&mut g, b"m=0").is_some());
        assert!(command(&mut g, b"a=T,s=223,v=287,c=1,r=1,m=1").is_none());
        assert!(g.deadline().is_none());
    }

    #[test]
    fn png_preserves_rgba() {
        let bytes = encode_rgba_png(1, 1, &[255, 0, 128, 64]).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(pixels, [255, 0, 128, 64]);
    }
}
