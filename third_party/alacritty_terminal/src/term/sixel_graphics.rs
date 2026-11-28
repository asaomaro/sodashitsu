use super::kitty_graphics::{CompletedImage, encode_rgba_png};
use crate::vte::ansi::Rgb;
use std::time::{Duration, Instant};

pub(super) struct SixelFrame {
    pub deadline: Instant,
    pub bytes: Vec<u8>,
    pub cell: (u16, u16),
    pub background: Option<Rgb>,
}
impl SixelFrame {
    pub fn new(cell: (u16, u16), background: Option<Rgb>) -> Self {
        Self {
            deadline: Instant::now() + Duration::from_secs(10),
            bytes: Vec::new(),
            cell,
            background,
        }
    }
    pub fn complete(self) -> Option<CompletedImage> {
        let (width, height) = scan(&self.bytes, None)?;
        let cols = width.checked_add(self.cell.0 as usize - 1)? / self.cell.0 as usize;
        let rows = height.checked_add(self.cell.1 as usize - 1)? / self.cell.1 as usize;
        let pw = cols.checked_mul(self.cell.0 as usize)?;
        let ph = rows.checked_mul(self.cell.1 as usize)?;
        if pw > 1024 || ph > 1024 || pw.checked_mul(ph)? > 64000 || cols.checked_mul(rows)? > 1024 {
            return None;
        }
        let mut pixels = vec![0; pw.checked_mul(ph)?.checked_mul(4)?];
        if let Some(c) = self.background {
            for y in 0..height {
                for x in 0..width {
                    let i = (y * pw + x) * 4;
                    pixels[i..i + 4].copy_from_slice(&[c.r, c.g, c.b, 255]);
                }
            }
        }
        scan(&self.bytes, Some((&mut pixels, pw)))?;
        Some(CompletedImage {
            png: encode_rgba_png(pw, ph, &pixels)?,
            cols,
            rows,
        })
    }
}

fn number(data: &[u8], at: &mut usize) -> Option<usize> {
    let start = *at;
    let mut n = 0usize;
    while *at < data.len() && data[*at].is_ascii_digit() {
        n = n
            .checked_mul(10)?
            .checked_add((data[*at] - b'0') as usize)?;
        *at += 1;
    }
    (start != *at).then_some(n)
}
fn separator(data: &[u8], at: &mut usize) -> Option<()> {
    if data.get(*at) != Some(&b';') {
        return None;
    }
    *at += 1;
    Some(())
}
fn hls(h: usize, l: usize, s: usize) -> [u8; 3] {
    let h = ((h + 240) % 360) as f64 / 60.0;
    let l = l as f64 / 100.0;
    let s = s as f64 / 100.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as usize {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [
        ((r + m) * 255.0 + 0.5) as u8,
        ((g + m) * 255.0 + 0.5) as u8,
        ((b + m) * 255.0 + 0.5) as u8,
    ]
}
fn scan(data: &[u8], mut output: Option<(&mut [u8], usize)>) -> Option<(usize, usize)> {
    let mut i = 0;
    if data.get(i) != Some(&b'"') {
        return None;
    }
    i += 1;
    let pan = number(data, &mut i)?;
    separator(data, &mut i)?;
    let pad = number(data, &mut i)?;
    separator(data, &mut i)?;
    let mut width = number(data, &mut i)?;
    separator(data, &mut i)?;
    let mut height = number(data, &mut i)?;
    if pan != 1 || pad != 1 || width == 0 || height == 0 || width > 1024 || height > 1024 {
        return None;
    }
    let (mut x, mut y, mut work, mut selected) = (0usize, 0usize, 0usize, 0usize);
    let mut palette: [Option<[u8; 3]>; 256] = [None; 256];
    while i < data.len() {
        let b = data[i];
        i += 1;
        match b {
            b'#' => {
                selected = number(data, &mut i)?;
                if selected >= 256 {
                    return None;
                }
                if data.get(i) == Some(&b';') {
                    i += 1;
                    let mode = number(data, &mut i)?;
                    separator(data, &mut i)?;
                    let a = number(data, &mut i)?;
                    separator(data, &mut i)?;
                    let b = number(data, &mut i)?;
                    separator(data, &mut i)?;
                    let c = number(data, &mut i)?;
                    palette[selected] = Some(match mode {
                        2 if a <= 100 && b <= 100 && c <= 100 => [
                            ((a * 255 + 50) / 100) as u8,
                            ((b * 255 + 50) / 100) as u8,
                            ((c * 255 + 50) / 100) as u8,
                        ],
                        1 if a <= 360 && b <= 100 && c <= 100 => hls(a, b, c),
                        _ => return None,
                    });
                }
            }
            b'$' => x = 0,
            b'-' => {
                x = 0;
                y = y.checked_add(6)?;
            }
            b'!' | b'?'..=b'~' => {
                let (count, bits) = if b == b'!' {
                    let n = number(data, &mut i)?;
                    let ch = *data.get(i)?;
                    i += 1;
                    if n == 0 || !(b'?'..=b'~').contains(&ch) {
                        return None;
                    }
                    (n, ch - b'?')
                } else {
                    (1, b - b'?')
                };
                work = work.checked_add(count.checked_mul(6)?)?;
                if work > 524288 {
                    return None;
                }
                let end = x.checked_add(count)?;
                if end > 1024 {
                    return None;
                }
                width = width.max(end);
                if bits != 0 {
                    let color = palette[selected]?;
                    for bit in 0..6 {
                        if bits & (1 << bit) != 0 {
                            let yy = y.checked_add(bit)?;
                            if yy >= 1024 {
                                return None;
                            }
                            height = height.max(yy + 1);
                            if let Some((ref mut pixels, pw)) = output {
                                for xx in x..end {
                                    let at = (yy * pw + xx) * 4;
                                    pixels
                                        .get_mut(at..at + 4)?
                                        .copy_from_slice(&[color[0], color[1], color[2], 255]);
                                }
                            }
                        }
                    }
                }
                x = end;
            }
            _ => return None,
        }
    }
    Some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raster_extent_and_padding() {
        let mut f = SixelFrame::new((3, 4), None);
        f.bytes = b"\"1;1;1;1#1;2;100;0;0~-~".to_vec();
        assert_eq!(scan(&f.bytes, None), Some((1, 12)));
        let image = f.complete().unwrap();
        assert_eq!((image.cols, image.rows), (1, 3));
        let mut reader = png::Decoder::new(std::io::Cursor::new(image.png))
            .read_info()
            .unwrap();
        let mut data = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut data).unwrap();
        assert_eq!(&data[..4], &[255, 0, 0, 255]);
        assert_eq!(&data[4..8], &[0, 0, 0, 0]);
    }
    #[test]
    fn allocation_and_work_limits_at_boundaries() {
        for (raster, cell, accepted) in [
            ("256;250", (16, 10), true),
            ("257;250", (16, 10), false),
            ("1024;1", (1, 1), true),
            ("1025;1", (2, 1), false),
            ("32;32", (1, 1), true),
            ("33;32", (1, 1), false),
        ] {
            let mut frame = SixelFrame::new(cell, None);
            frame.bytes = format!("\"1;1;{raster}?").into_bytes();
            assert_eq!(frame.complete().is_some(), accepted, "{raster} {cell:?}");
        }
        let mut body = b"\"1;1;1;1".to_vec();
        for _ in 0..85 {
            body.extend_from_slice(b"!1024?$");
        }
        body.extend_from_slice(b"!341?");
        assert!(scan(&body, None).is_some()); // 87,381 × 6 = 524,286.
        body.extend_from_slice(b"$!2?");
        assert!(scan(&body, None).is_none()); // 524,298 candidates.
    }

    #[test]
    fn strict_syntax_palette_and_budget() {
        for data in [
            &b"~"[..],
            &b"\"1;1;1;1~"[..],
            &b"\"2;1;1;1?"[..],
            &b"\"1;1;1;1!0?"[..],
            &b"\"1;1;1;1!87382?"[..],
            &b"\"1;1;1;1#256"[..],
        ] {
            assert!(scan(data, None).is_none());
        }
        assert_eq!(hls(0, 50, 100), [0, 0, 255]);
        assert_eq!(hls(120, 50, 100), [255, 0, 0]);
        assert_eq!(scan(b"\"1;1;1;17#1;2;100;0;0~-~", None), Some((1, 17)));
    }
}
