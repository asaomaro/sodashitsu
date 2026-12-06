//! Incremental bounded helper NDJSON framing. No lossy UTF-8 repair.
use sodashitsu_protocol::desktop_view::HELPER_LINE_BYTES;
const READ_CHUNK: usize = 8192;
#[derive(Default)]
pub(super) struct Framer {
    pending: Vec<u8>,
}
impl Framer {
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<Vec<u8>>, ()> {
        if bytes.len() > READ_CHUNK {
            return Err(());
        }
        let mut lines = Vec::new();
        for &byte in bytes {
            if byte == b'\n' {
                if self.pending.is_empty() || std::str::from_utf8(&self.pending).is_err() {
                    return Err(());
                }
                lines.push(std::mem::take(&mut self.pending));
            } else {
                if self.pending.len() >= HELPER_LINE_BYTES {
                    return Err(());
                }
                self.pending.push(byte);
            }
        }
        Ok(lines)
    }
    pub fn finish(&self) -> Result<(), ()> {
        if self.pending.is_empty() {
            Ok(())
        } else {
            Err(())
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handles_split_utf8_and_requires_complete_lines() {
        let mut f = Framer::default();
        let data = "{\"v\":\"舵\"}\n".as_bytes();
        let offset = data.iter().position(|b| *b >= 128).unwrap() + 1;
        assert!(f.push(&data[..offset]).unwrap().is_empty());
        assert_eq!(
            f.push(&data[offset..]).unwrap(),
            vec!["{\"v\":\"舵\"}".as_bytes().to_vec()]
        );
        assert!(f.finish().is_ok());
        f.push(b"{").unwrap();
        assert!(f.finish().is_err());
    }
    #[test]
    fn rejects_invalid_utf8_and_unbounded_line() {
        let mut f = Framer::default();
        assert!(f.push(&[0xff, b'\n']).is_err());
        let mut f = Framer::default();
        for _ in 0..(HELPER_LINE_BYTES / READ_CHUNK) {
            assert!(f.push(&[b'x'; READ_CHUNK]).is_ok());
        }
        assert!(f.push(b"x").is_err());
    }
}
