//! Bounded helper frame decoding. Header probe is not a JPEG pixel decode.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use sodashitsu_protocol::desktop_view::{FrameInfo, JPEG_BYTES};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    #[serde(rename = "type")]
    kind: String,
    info: FrameInfo,
    data: String,
}

// `value` is consumed from helper::parse's single bounded, duplicate-key-safe
// parse. Frame and FrameInfo still reject unknown keys and wrong field types.
pub(super) fn packet(
    value: serde_json::Value,
    width: u16,
    expected: u64,
) -> Result<(u64, Vec<u8>), ()> {
    let frame: Frame = serde_json::from_value(value).map_err(|_| ())?;
    if frame.kind != "frame"
        || !frame.info.valid(width)
        || frame.info.seq != expected
        || frame.data.len() > ((JPEG_BYTES + 2) / 3) * 4
    {
        return Err(());
    }
    let jpeg = STANDARD.decode(frame.data.as_bytes()).map_err(|_| ())?;
    if jpeg.is_empty()
        || jpeg.len() > JPEG_BYTES
        || !matches!(imagesize::image_type(&jpeg), Ok(imagesize::ImageType::Jpeg))
    {
        return Err(());
    }
    let size = imagesize::blob_size(&jpeg).map_err(|_| ())?;
    if size.width != usize::from(frame.info.width) || size.height != usize::from(frame.info.height)
    {
        return Err(());
    }
    let packet = frame.info.packet(&jpeg, width).map_err(|_| ())?;
    Ok((frame.info.seq, packet))
}

#[cfg(test)]
mod tests {
    use super::super::helper::{self, Message};
    use super::*;
    use sodashitsu_protocol::desktop_view::{HEADER_BYTES, HELPER_LINE_BYTES};

    // Existing 1×1 smoke fixtures: scripts/smoke_terminal_clipboard.py.
    const JPEG: &str = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/wAALCAABAAEBAREA/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/9oACAEBAAA/ACv/2Q==";
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGNoAAAAggCBd81ytgAAAABJRU5ErkJggg==";
    fn line(data: &str, seq: u64, width: u16, height: u16) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({"type":"frame","info":{
            "seq":seq,"width":width,"height":height,"format":"image/jpeg",
            "captureMs":0,"encodeMs":0,"timing":"unavailable","sourceInputSeq":0
        },"data":data}))
        .unwrap()
    }
    #[test]
    fn existing_jpeg_reaches_browser_packet_with_exact_header_and_bytes() {
        let Message::Frame { seq, packet } =
            helper::parse(&line(JPEG, 1, 1, 1), 1280, 1, false, false, false).unwrap()
        else {
            panic!("expected frame")
        };
        assert_eq!(seq, 1);
        let header_len = u16::from_be_bytes([packet[0], packet[1]]) as usize;
        assert!(header_len > 0 && header_len <= HEADER_BYTES);
        let info: FrameInfo = serde_json::from_slice(&packet[2..2 + header_len]).unwrap();
        assert_eq!(
            (info.seq, info.width, info.height, info.format.as_str()),
            (1, 1, 1, "image/jpeg")
        );
        assert_eq!(&packet[2 + header_len..], STANDARD.decode(JPEG).unwrap());
    }
    #[test]
    fn mismatched_dimensions_non_jpeg_invalid_base64_and_sequence_are_rejected() {
        assert!(helper::parse(&line(JPEG, 1, 2, 1), 1280, 1, false, false, false).is_err());
        assert!(helper::parse(&line(JPEG, 1, 1, 2), 1280, 1, false, false, false).is_err());
        assert!(helper::parse(&line(PNG, 1, 1, 1), 1280, 1, false, false, false).is_err());
        assert!(helper::parse(&line("%%%", 1, 1, 1), 1280, 1, false, false, false).is_err());
        assert!(helper::parse(&line(JPEG, 2, 1, 1), 1280, 1, false, false, false).is_err());
        assert!(helper::parse(&line(JPEG, 1, 1, 1), 0, 1, false, false, false).is_err());
    }
    #[test]
    fn bounds_and_strict_frame_schema_remain_enforced() {
        let encoded_too_large = "A".repeat(((JPEG_BYTES + 2) / 3) * 4 + 4);
        assert!(
            helper::parse(
                &line(&encoded_too_large, 1, 1, 1),
                1280,
                1,
                false,
                false,
                false
            )
            .is_err()
        );
        assert!(
            helper::parse(
                &vec![b' '; HELPER_LINE_BYTES + 1],
                1280,
                1,
                false,
                false,
                false
            )
            .is_err()
        );
        let mut extra: serde_json::Value = serde_json::from_slice(&line(JPEG, 1, 1, 1)).unwrap();
        extra["info"]["unexpected"] = serde_json::json!(true);
        assert!(
            helper::parse(
                &serde_json::to_vec(&extra).unwrap(),
                1280,
                1,
                false,
                false,
                false
            )
            .is_err()
        );
        let duplicate = String::from_utf8(line(JPEG, 1, 1, 1)).unwrap().replacen(
            "\"type\":\"frame\"",
            "\"type\":\"frame\",\"type\":\"frame\"",
            1,
        );
        assert!(helper::parse(duplicate.as_bytes(), 1280, 1, false, false, false).is_err());
    }
}
