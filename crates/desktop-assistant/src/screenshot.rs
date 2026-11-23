//! Bounded one-shot acquisition and PNG encoding for the native X11 window.
use std::{
    io::{self, Write},
    time::{Duration, Instant},
};

pub const SELECTION_LIFETIME: Duration = Duration::from_secs(30);
pub const PNG_BYTES: usize = 8 * 1024 * 1024;
const MAX_SIDE: u32 = 8192;
const MAX_PIXELS: u32 = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Unsupported,
    Expired,
    Changed,
    Used,
    Bounds,
    Read,
    Pixels,
    PngLimit,
    Encode,
}

pub fn x11_backend(display_type: &str) -> Result<(), Error> {
    if display_type == "GdkX11Display" {
        Ok(())
    } else {
        Err(Error::Unsupported)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: i32,
}

impl Area {
    pub fn pixels(self) -> Result<(u32, u32), Error> {
        let extent = |length: i32| {
            u32::try_from(length.checked_mul(self.scale).ok_or(Error::Bounds)?)
                .map_err(|_| Error::Bounds)
        };
        if self.x < 0 || self.y < 0 || self.width <= 0 || self.height <= 0 || self.scale <= 0 {
            return Err(Error::Bounds);
        }
        let (width, height) = (extent(self.width)?, extent(self.height)?);
        dimensions(width, height)?;
        Ok((width, height))
    }

    fn inside(self, root: (i32, i32)) -> Result<(), Error> {
        self.pixels()?;
        if self
            .x
            .checked_add(self.width)
            .is_none_or(|end| end > root.0)
            || self
                .y
                .checked_add(self.height)
                .is_none_or(|end| end > root.1)
        {
            return Err(Error::Bounds);
        }
        Ok(())
    }
}

fn dimensions(width: u32, height: u32) -> Result<(), Error> {
    if width == 0
        || height == 0
        || width > MAX_SIDE
        || height > MAX_SIDE
        || width * height > MAX_PIXELS
    {
        return Err(Error::Bounds);
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor<K> {
    pub identity: K,
    pub area: Area,
}

pub struct Choice<K> {
    listed: Instant,
    generation: u64,
    expected: Monitor<K>,
    used: bool,
}

impl<K: PartialEq> Choice<K> {
    pub fn new(listed: Instant, generation: u64, expected: Monitor<K>) -> Self {
        Self {
            listed,
            generation,
            expected,
            used: false,
        }
    }

    pub fn capture<T>(
        &mut self,
        display_type: &str,
        current: (u64, Option<&Monitor<K>>),
        root: (i32, i32),
        now: Instant,
        read: impl FnOnce(Area) -> Result<T, Error>,
    ) -> Result<T, Error> {
        if self.used {
            return Err(Error::Used);
        }
        x11_backend(display_type)?;
        if now
            .checked_duration_since(self.listed)
            .is_none_or(|age| age >= SELECTION_LIFETIME)
        {
            return Err(Error::Expired);
        }
        if current != (self.generation, Some(&self.expected)) {
            return Err(Error::Changed);
        }
        let area = self.expected.area;
        area.inside(root)?;
        self.used = true;
        read(area)
    }
}

pub struct Pixels<'a> {
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    pub channels: usize,
    pub bytes: &'a [u8],
}

struct PngBuffer {
    bytes: Vec<u8>,
    limit: usize,
}

impl Write for PngBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.limit - self.bytes.len() {
            return Err(io::Error::from(io::ErrorKind::FileTooLarge));
        }
        let required = self.bytes.len() + bytes.len();
        if required > self.bytes.capacity() {
            let capacity = (self.bytes.capacity().saturating_mul(2))
                .max(required)
                .min(self.limit);
            self.bytes
                .try_reserve_exact(capacity - self.bytes.len())
                .map_err(io::Error::other)?;
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn encoding_error(error: png::EncodingError) -> Error {
    match error {
        png::EncodingError::IoError(cause) if cause.kind() == io::ErrorKind::FileTooLarge => {
            Error::PngLimit
        }
        _ => Error::Encode,
    }
}

pub fn encode_png(pixels: Pixels<'_>) -> Result<Vec<u8>, Error> {
    encode_bounded(pixels, PNG_BYTES)
}

fn encode_bounded(pixels: Pixels<'_>, limit: usize) -> Result<Vec<u8>, Error> {
    dimensions(pixels.width, pixels.height)?;
    let color = match pixels.channels {
        3 => png::ColorType::Rgb,
        4 => png::ColorType::Rgba,
        _ => return Err(Error::Pixels),
    };
    let row_bytes = pixels.width as usize * pixels.channels;
    let height = pixels.height as usize;
    let last_start = pixels.stride.checked_mul(height - 1).ok_or(Error::Pixels)?;
    let minimum = last_start.checked_add(row_bytes).ok_or(Error::Pixels)?;
    if pixels.stride < row_bytes || pixels.bytes.len() < minimum {
        return Err(Error::Pixels);
    }
    let mut output = PngBuffer {
        bytes: Vec::new(),
        limit,
    };
    {
        let mut encoder = png::Encoder::new(&mut output, pixels.width, pixels.height);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(encoding_error)?;
        let mut stream = writer.stream_writer().map_err(encoding_error)?;
        for y in 0..height {
            let start = y * pixels.stride;
            stream
                .write_all(&pixels.bytes[start..start + row_bytes])
                .map_err(|error| encoding_error(png::EncodingError::IoError(error)))?;
        }
        stream.finish().map_err(encoding_error)?;
        writer.finish().map_err(encoding_error)?;
    }
    Ok(output.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, io::Cursor};

    const AREA: Area = Area {
        x: 20,
        y: 5,
        width: 50,
        height: 30,
        scale: 2,
    };
    const ROOT: (i32, i32) = (200, 100);

    #[test]
    fn only_a_valid_unexpired_choice_reads_once() {
        let now = Instant::now();
        let source = Monitor {
            identity: 1,
            area: AREA,
        };
        let reads = Cell::new(0);
        let read = |area: Area| {
            reads.set(reads.get() + 1);
            assert_eq!(area, AREA);
            Ok(area.pixels().unwrap())
        };
        let listed = Choice::new(now, 1, source.clone());
        let mut stale = listed;
        assert_eq!(
            stale.capture("GdkX11Display", (2, Some(&source)), ROOT, now, read),
            Err(Error::Changed)
        );
        assert_eq!(reads.get(), 0);
        let mut choice = Choice::new(now, 1, source.clone());
        let before = now + SELECTION_LIFETIME - Duration::from_millis(1);
        assert_eq!(
            choice.capture("GdkX11Display", (1, Some(&source)), ROOT, before, read),
            Ok((100, 60))
        );
        assert_eq!(
            choice.capture("GdkX11Display", (1, Some(&source)), ROOT, before, read),
            Err(Error::Used)
        );
        assert_eq!(reads.get(), 1);
        let mut failed = Choice::new(now, 1, source.clone());
        let capture = |choice: &mut Choice<i32>| {
            choice.capture::<()>("GdkX11Display", (1, Some(&source)), ROOT, now, |_| {
                reads.set(reads.get() + 1);
                Err(Error::Read)
            })
        };
        assert_eq!(capture(&mut failed), Err(Error::Read));
        assert_eq!(capture(&mut failed), Err(Error::Used));
        assert_eq!(reads.get(), 2);
    }

    #[test]
    fn rejects_equal_rectangle_with_a_different_monitor_or_changed_state() {
        let now = Instant::now();
        let source = Monitor {
            identity: 1,
            area: AREA,
        };
        let other = Monitor {
            identity: 2,
            area: AREA,
        };
        let moved = Monitor {
            identity: 1,
            area: Area { x: 30, ..AREA },
        };
        let read = |_| panic!("invalid choice must not read pixels");
        for (backend, current, root, time, expected) in [
            (
                "GdkWaylandDisplay",
                Some(&source),
                ROOT,
                now,
                Error::Unsupported,
            ),
            ("GdkX11Display", Some(&other), ROOT, now, Error::Changed),
            ("GdkX11Display", Some(&moved), ROOT, now, Error::Changed),
            ("GdkX11Display", None, ROOT, now, Error::Changed),
            ("GdkX11Display", Some(&source), (40, 40), now, Error::Bounds),
            (
                "GdkX11Display",
                Some(&source),
                ROOT,
                now + SELECTION_LIFETIME,
                Error::Expired,
            ),
        ] {
            let mut choice = Choice::new(now, 1, source.clone());
            assert_eq!(
                choice.capture::<()>(backend, (1, current), root, time, read),
                Err(expected)
            );
        }
    }

    #[test]
    fn bounds_physical_pixels_before_reading_and_handles_overflow() {
        for invalid in [
            Area { x: -1, ..AREA },
            Area {
                width: i32::MAX,
                ..AREA
            },
            Area {
                width: 8192,
                height: 3000,
                scale: 1,
                ..AREA
            },
            Area {
                height: 4097,
                scale: 2,
                ..AREA
            },
            Area { scale: 0, ..AREA },
        ] {
            assert_eq!(invalid.pixels(), Err(Error::Bounds));
        }
        let limit = Area {
            width: 4096,
            height: 1024,
            ..AREA
        };
        assert_eq!(limit.pixels(), Ok((8192, 2048)));
    }

    #[test]
    fn png_keeps_only_the_pixels_under_the_streamed_byte_limit() {
        let screenshot = || Pixels {
            width: 2,
            height: 2,
            stride: 8,
            channels: 3,
            bytes: &[1, 2, 3, 4, 5, 6, 240, 240, 7, 8, 9, 10, 11, 12],
        };
        let encoded = encode_png(screenshot()).unwrap();
        let mut png = png::Decoder::new(Cursor::new(encoded)).read_info().unwrap();
        let mut raw = vec![0; png.output_buffer_size().unwrap()];
        let frame = png.next_frame(&mut raw).unwrap();
        assert_eq!((frame.width, frame.height), (2, 2));
        assert_eq!(raw, (1..=12).collect::<Vec<_>>());
        assert_eq!(encode_bounded(screenshot(), 22), Err(Error::PngLimit));
        assert_eq!(
            encode_png(Pixels {
                stride: 5,
                ..screenshot()
            }),
            Err(Error::Pixels)
        );
        assert_eq!(
            encode_png(Pixels {
                bytes: &[0; 13],
                ..screenshot()
            }),
            Err(Error::Pixels)
        );
    }
}
