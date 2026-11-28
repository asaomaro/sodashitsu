use std::io::{self, Write};
use std::time::{Duration, Instant};

use base64::{
    engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
    Engine,
};

const KITTY_BASE64: GeneralPurpose = GeneralPurpose::new(
    &base64::alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_allow_trailing_bits(true),
);

#[derive(Default)]
pub(super) struct KittyGraphics {
    apc: Option<KittyApc>,
    transfer: Option<KittyTransfer>,
}
struct KittyApc {
    header: Vec<u8>,
    body: Vec<u8>,
    in_body: bool,
    deadline: Instant,
}
struct KittyTransfer {
    width: usize,
    height: usize,
    cols: usize,
    rows: usize,
    raw: Vec<u8>,
    commands: usize,
    deadline: Instant,
}
pub(super) struct CompletedImage {
    pub png: Vec<u8>,
    pub cols: usize,
    pub rows: usize,
}

impl KittyGraphics {
    pub fn pending(&self) -> bool { self.apc.is_some() || self.transfer.is_some() }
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
    pub fn end(&mut self) -> Option<CompletedImage> {
        self.expire(Instant::now());
        let a = self.apc.take()?;
        let result = self.accept(a);
        if result.is_none() {
            self.transfer = None;
        }
        result.flatten()
    }
    // Outer Option indicates a valid command; inner indicates a completed image.
    fn accept(&mut self, a: KittyApc) -> Option<Option<CompletedImage>> {
        let mut action = None;
        let mut medium = None;
        let mut format = None;
        let mut width = None;
        let mut height = None;
        let mut cols = None;
        let mut rows = None;
        let mut more = None;
        let mut quiet = None;
        if !a.header.is_empty() {
            for field in a.header.split(|b| *b == b',') {
                let pos = field.iter().position(|b| *b == b'=')?;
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
                    _ => return None,
                };
                if target.replace(value).is_some() {
                    return None;
                }
            }
        }
        if quiet.is_some_and(|v| !matches!(v, b"0" | b"1" | b"2")) {
            return None;
        }
        let more = match more {
            None | Some(b"0") => false,
            Some(b"1") => true,
            _ => return None,
        };
        let raw = if a.body.is_empty() {
            Vec::new()
        } else {
            if a.body.len() % 4 != 0 {
                return None;
            }
            KITTY_BASE64.decode(&a.body).ok()?
        };
        if action.is_some() {
            if action != Some(b"T")
                || !matches!(medium, None | Some(b"d"))
                || !matches!(format, None | Some(b"32"))
            {
                return None;
            }
            let (width, height, cols, rows) = (
                number(width?)?,
                number(height?)?,
                number(cols?)?,
                number(rows?)?,
            );
            if width > 1024
                || height > 1024
                || width.checked_mul(height)? > 64000
                || cols.checked_mul(rows)? > 1024
            {
                return None;
            }
            self.transfer = Some(KittyTransfer {
                width,
                height,
                cols,
                rows,
                raw: Vec::with_capacity(width.checked_mul(height)?.checked_mul(4)?),
                commands: 0,
                deadline: a.deadline,
            });
        } else if medium.is_some()
            || format.is_some()
            || width.is_some()
            || height.is_some()
            || cols.is_some()
            || rows.is_some()
            || !a.header.split(|b| *b == b',').any(|f| f.starts_with(b"m="))
        {
            return None;
        }
        let t = self.transfer.as_mut()?;
        t.commands += 1;
        let expected = t.width.checked_mul(t.height)?.checked_mul(4)?;
        if t.commands > 1024 || t.raw.len().checked_add(raw.len())? > expected {
            return None;
        }
        t.raw.extend_from_slice(&raw);
        if more {
            return Some(None);
        }
        let t = self.transfer.take()?;
        if t.raw.len() != expected {
            return None;
        }
        let png = encode(&t)?;
        Some(Some(CompletedImage {
            png,
            cols: t.cols,
            rows: t.rows,
        }))
    }
}
fn number(bytes: &[u8]) -> Option<usize> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let n = std::str::from_utf8(bytes).ok()?.parse().ok()?;
    if n == 0 {
        None
    } else {
        Some(n)
    }
}
struct Limited(Vec<u8>);
impl Write for Limited {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.0.len() + data.len() > 48000 {
            return Err(io::Error::other("PNG limit"));
        }
        self.0.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn encode(t: &KittyTransfer) -> Option<Vec<u8>> {
    encode_rgba_png(t.width, t.height, &t.raw)
}
pub(super) fn encode_rgba_png(width: usize, height: usize, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut output = Limited(Vec::with_capacity(48000));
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
    use super::*;
    fn command(g: &mut KittyGraphics, bytes: &[u8]) -> Option<CompletedImage> {
        g.start();
        for &byte in bytes {
            g.put(byte);
        }
        g.end()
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
            &b"a=T,f=24,s=1,v=1,c=1,r=1;/wCAQA=="[..],
            &b"a=T,s=1,v=1,c=1,r=1,C=1;/wCAQA=="[..],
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
        assert!(g.end().is_none());
        assert!(g.deadline().is_none());
        assert!(command(&mut g, b"a=T,s=1,v=1,c=1,r=1;/wCAQA==").is_some());
    }

    #[test]
    fn png_encoded_budget_rejects_high_entropy() {
        let mut state = 0x12345678u32;
        let raw = (0..256000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect();
        let t = KittyTransfer {
            width: 320,
            height: 200,
            cols: 1,
            rows: 1,
            raw,
            commands: 1,
            deadline: Instant::now(),
        };
        assert!(encode(&t).is_none());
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
        let t = KittyTransfer {
            width: 1,
            height: 1,
            cols: 1,
            rows: 1,
            raw: vec![255, 0, 128, 64],
            commands: 1,
            deadline: Instant::now(),
        };
        let bytes = encode(&t).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(pixels, [255, 0, 128, 64]);
    }
}
