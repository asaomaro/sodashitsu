//! Bounded one-shot acquisition and PNG encoding for the native X11 window.
use std::{
    fs::OpenOptions,
    io::{self, Write},
    path::{Path, PathBuf},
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
    Cancelled,
    Denied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayBackend {
    X11,
    Wayland,
}

pub fn x11_backend(display_type: &str) -> Result<(), Error> {
    if display_type == "GdkX11Display" {
        Ok(())
    } else {
        Err(Error::Unsupported)
    }
}

pub fn linux_backend(display_type: &str) -> Result<DisplayBackend, Error> {
    match display_type {
        "GdkX11Display" => Ok(DisplayBackend::X11),
        "GdkWaylandDisplay" => Ok(DisplayBackend::Wayland),
        _ => Err(Error::Unsupported),
    }
}

pub fn validate_dimensions(width: u32, height: u32) -> Result<(), Error> {
    dimensions(width, height)
}

/// Validate an `org.freedesktop.portal.Request::Response` result for Screenshot.
pub fn validate_portal_response(response_code: u32, uri: Option<&str>) -> Result<PathBuf, Error> {
    match response_code {
        0 => {}
        1 => return Err(Error::Cancelled),
        2 => return Err(Error::Denied),
        _ => return Err(Error::Read),
    }
    let raw = uri.ok_or(Error::Read)?;
    let encoded = if let Some(rest) = raw.strip_prefix("file://localhost/") {
        rest
    } else if let Some(rest) = raw.strip_prefix("file:///") {
        rest
    } else {
        return Err(Error::Read);
    };
    let mut bytes = Vec::with_capacity(encoded.len() + 1);
    bytes.push(b'/');
    let raw_bytes = encoded.as_bytes();
    let mut i = 0;
    while i < raw_bytes.len() {
        let byte = if raw_bytes[i] == b'%' {
            if i + 2 >= raw_bytes.len() {
                return Err(Error::Read);
            }
            let hi = hex_nibble(raw_bytes[i + 1]).ok_or(Error::Read)?;
            let lo = hex_nibble(raw_bytes[i + 2]).ok_or(Error::Read)?;
            i += 3;
            (hi << 4) | lo
        } else {
            i += 1;
            raw_bytes[i - 1]
        };
        if byte == 0 {
            return Err(Error::Read);
        }
        bytes.push(byte);
    }
    let decoded = String::from_utf8(bytes).map_err(|_| Error::Read)?;
    let path = PathBuf::from(decoded);
    if !path.is_absolute() {
        return Err(Error::Read);
    }
    Ok(path)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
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

/// Physical pixel rectangle on a virtual desktop (supports negative multi-monitor coordinates).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VirtualRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl VirtualRect {
    pub fn pixels(self) -> Result<(u32, u32), Error> {
        if self.width <= 0 || self.height <= 0 {
            return Err(Error::Bounds);
        }
        let width = u32::try_from(self.width).map_err(|_| Error::Bounds)?;
        let height = u32::try_from(self.height).map_err(|_| Error::Bounds)?;
        dimensions(width, height)?;
        Ok((width, height))
    }

    pub fn inside(self, desktop: VirtualRect) -> Result<(), Error> {
        self.pixels()?;
        if desktop.width <= 0 || desktop.height <= 0 {
            return Err(Error::Bounds);
        }
        let right = self.left.checked_add(self.width).ok_or(Error::Bounds)?;
        let bottom = self.top.checked_add(self.height).ok_or(Error::Bounds)?;
        let desktop_right = desktop
            .left
            .checked_add(desktop.width)
            .ok_or(Error::Bounds)?;
        let desktop_bottom = desktop
            .top
            .checked_add(desktop.height)
            .ok_or(Error::Bounds)?;
        if self.left < desktop.left
            || self.top < desktop.top
            || right > desktop_right
            || bottom > desktop_bottom
        {
            return Err(Error::Bounds);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualMonitor<K> {
    pub identity: K,
    pub rect: VirtualRect,
}

pub struct VirtualChoice<K> {
    listed: Instant,
    generation: u64,
    expected: VirtualMonitor<K>,
    used: bool,
}

impl<K: PartialEq> VirtualChoice<K> {
    pub fn new(listed: Instant, generation: u64, expected: VirtualMonitor<K>) -> Self {
        Self {
            listed,
            generation,
            expected,
            used: false,
        }
    }

    pub fn capture<T>(
        &mut self,
        current: (u64, Option<&VirtualMonitor<K>>),
        desktop: VirtualRect,
        now: Instant,
        read: impl FnOnce(VirtualRect) -> Result<T, Error>,
    ) -> Result<T, Error> {
        if self.used {
            return Err(Error::Used);
        }
        if now
            .checked_duration_since(self.listed)
            .is_none_or(|age| age >= SELECTION_LIFETIME)
        {
            return Err(Error::Expired);
        }
        if current != (self.generation, Some(&self.expected)) {
            return Err(Error::Changed);
        }
        let rect = self.expected.rect;
        rect.inside(desktop)?;
        self.used = true;
        read(rect)
    }
}

/// Convert a top-down 32-bit BGRA buffer to opaque RGBA bytes suitable for `encode_png`.
pub fn bgra_to_rgba(bgra: &[u8], width: u32, height: u32, stride: usize) -> Result<Vec<u8>, Error> {
    dimensions(width, height)?;
    let row_bytes = (width as usize).checked_mul(4).ok_or(Error::Pixels)?;
    let h = height as usize;
    let last_start = stride.checked_mul(h - 1).ok_or(Error::Pixels)?;
    let minimum = last_start.checked_add(row_bytes).ok_or(Error::Pixels)?;
    if stride < row_bytes || bgra.len() < minimum {
        return Err(Error::Pixels);
    }
    let total = row_bytes.checked_mul(h).ok_or(Error::Pixels)?;
    let mut rgba = vec![0u8; total];
    for y in 0..h {
        let src = &bgra[y * stride..y * stride + row_bytes];
        let dst = &mut rgba[y * row_bytes..(y + 1) * row_bytes];
        for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = 255;
        }
    }
    Ok(rgba)
}

/// Write a new PNG file without overwriting any existing file.
pub fn write_png_new(path: &Path, png_bytes: &[u8]) -> io::Result<()> {
    if png_bytes.is_empty() || png_bytes.len() > PNG_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "PNG size out of bounds",
        ));
    }
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(png_bytes)?;
    file.sync_all()?;
    Ok(())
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

    #[test]
    fn virtual_choice_enforces_expiry_change_single_use_and_negative_bounds() {
        let now = Instant::now();
        let desktop = VirtualRect {
            left: -1920,
            top: 0,
            width: 3840,
            height: 1080,
        };
        let secondary = VirtualMonitor {
            identity: "\\\\.\\DISPLAY2".to_string(),
            rect: VirtualRect {
                left: -1920,
                top: 0,
                width: 1920,
                height: 1080,
            },
        };
        let reads = Cell::new(0usize);

        // Expired choice must not read
        let mut expired = VirtualChoice::new(now, 1, secondary.clone());
        assert_eq!(
            expired.capture(
                (1, Some(&secondary)),
                desktop,
                now + SELECTION_LIFETIME,
                |_| {
                    reads.set(reads.get() + 1);
                    Ok(())
                }
            ),
            Err(Error::Expired)
        );
        assert_eq!(reads.get(), 0);

        // Replaced monitor / generation must not read
        let mut changed = VirtualChoice::new(now, 1, secondary.clone());
        let moved = VirtualMonitor {
            identity: secondary.identity.clone(),
            rect: VirtualRect {
                left: -1920,
                top: 0,
                width: 1280,
                height: 720,
            },
        };
        assert_eq!(
            changed.capture((1, Some(&moved)), desktop, now, |_| {
                reads.set(reads.get() + 1);
                Ok(())
            }),
            Err(Error::Changed)
        );
        assert_eq!(
            changed.capture((2, Some(&secondary)), desktop, now, |_| {
                reads.set(reads.get() + 1);
                Ok(())
            }),
            Err(Error::Changed)
        );
        assert_eq!(reads.get(), 0);

        // Oversized monitor must not read
        let huge = VirtualMonitor {
            identity: "\\\\.\\DISPLAY3".to_string(),
            rect: VirtualRect {
                left: 0,
                top: 0,
                width: 8193,
                height: 100,
            },
        };
        let mut huge_choice = VirtualChoice::new(now, 1, huge.clone());
        assert_eq!(
            huge_choice.capture(
                (1, Some(&huge)),
                VirtualRect {
                    left: 0,
                    top: 0,
                    width: 10000,
                    height: 10000,
                },
                now,
                |_| {
                    reads.set(reads.get() + 1);
                    Ok(())
                }
            ),
            Err(Error::Bounds)
        );
        assert_eq!(reads.get(), 0);

        // Valid negative-origin secondary monitor reads exactly once, second attempt fails with Used
        let mut valid = VirtualChoice::new(now, 1, secondary.clone());
        assert_eq!(
            valid.capture((1, Some(&secondary)), desktop, now, |r| {
                reads.set(reads.get() + 1);
                Ok(r)
            }),
            Ok(secondary.rect)
        );
        assert_eq!(reads.get(), 1);
        assert_eq!(
            valid.capture((1, Some(&secondary)), desktop, now, |_| {
                reads.set(reads.get() + 1);
                Ok(())
            }),
            Err(Error::Used)
        );
        assert_eq!(reads.get(), 1);
    }

    #[test]
    fn bgra_conversion_and_no_overwrite_png_save() {
        // 2x1 BGRA pixels: (B=10, G=20, R=30, A=0) and (B=40, G=50, R=60, A=128)
        let bgra = [10u8, 20, 30, 0, 40, 50, 60, 128];
        let rgba = bgra_to_rgba(&bgra, 2, 1, 8).unwrap();
        assert_eq!(rgba, vec![30, 20, 10, 255, 60, 50, 40, 255]);
        let png = encode_png(Pixels {
            width: 2,
            height: 1,
            stride: 8,
            channels: 4,
            bytes: &rgba,
        })
        .unwrap();

        let dir = std::env::temp_dir().join(format!(
            "soda-screenshot-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("capture.png");

        write_png_new(&target, &png).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), png);

        // Existing file must NOT be overwritten
        let sentinel = b"existing-sentinel-bytes";
        let existing = dir.join("existing.png");
        std::fs::write(&existing, sentinel).unwrap();
        let err = write_png_new(&existing, &png).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&existing).unwrap(), sentinel);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn linux_backend_and_portal_response_validation() {
        assert_eq!(linux_backend("GdkX11Display"), Ok(DisplayBackend::X11));
        assert_eq!(
            linux_backend("GdkWaylandDisplay"),
            Ok(DisplayBackend::Wayland)
        );
        assert_eq!(linux_backend("GdkBroadwayDisplay"), Err(Error::Unsupported));

        assert_eq!(validate_dimensions(1920, 1080), Ok(()));
        assert_eq!(validate_dimensions(8193, 1), Err(Error::Bounds));
        assert_eq!(validate_dimensions(4097, 4097), Err(Error::Bounds));

        assert_eq!(validate_portal_response(1, None), Err(Error::Cancelled));
        assert_eq!(validate_portal_response(2, None), Err(Error::Denied));
        assert_eq!(validate_portal_response(3, None), Err(Error::Read));
        assert_eq!(validate_portal_response(0, None), Err(Error::Read));

        assert_eq!(
            validate_portal_response(0, Some("file:///tmp/shot%20%E6%97%A5%E6%9C%AC.png")),
            Ok(PathBuf::from("/tmp/shot 日本.png"))
        );
        assert_eq!(
            validate_portal_response(0, Some("file://localhost/tmp/shot.png")),
            Ok(PathBuf::from("/tmp/shot.png"))
        );
        // Reject non-localhost authority, non-file scheme, malformed %, and NUL byte
        assert_eq!(
            validate_portal_response(0, Some("file://evil.example/tmp/shot.png")),
            Err(Error::Read)
        );
        assert_eq!(
            validate_portal_response(0, Some("https://example.com/shot.png")),
            Err(Error::Read)
        );
        assert_eq!(
            validate_portal_response(0, Some("file:///tmp/bad%2")),
            Err(Error::Read)
        );
        assert_eq!(
            validate_portal_response(0, Some("file:///tmp/bad%ZZ.png")),
            Err(Error::Read)
        );
        assert_eq!(
            validate_portal_response(0, Some("file:///tmp/nul%00.png")),
            Err(Error::Read)
        );
    }
}
