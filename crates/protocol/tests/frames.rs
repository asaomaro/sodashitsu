use sodashitsu_protocol::*;
use uuid::Uuid;
fn id() -> Uuid {
    Uuid::from_bytes([17; 16])
}
#[test]
fn raw_frames_roundtrip_and_borrow_binary_body() {
    let raw: Vec<u8> = (0..=255).collect();
    for input in [false, true] {
        let frame = if input {
            encode_input_frame(id(), &raw)
        } else {
            encode_output_frame(id(), &raw)
        }
        .unwrap();
        assert_eq!(
            &frame[..4],
            &[
                b'S',
                b'D',
                FRAME_VERSION,
                if input { INPUT } else { OUTPUT }
            ]
        );
        assert_eq!(&frame[4..HEADER_BYTES], id().as_bytes());
        let body = match decode_frame(&frame).unwrap() {
            Frame::Input { pane_id, bytes } => {
                assert!(input);
                assert_eq!(pane_id, id());
                bytes
            }
            Frame::Output { pane_id, chunk } => {
                assert!(!input);
                assert_eq!(pane_id, id());
                chunk
            }
            _ => panic!("raw frame"),
        };
        assert_eq!(body, raw);
        assert_eq!(body.as_ptr(), frame[HEADER_BYTES..].as_ptr());
    }
    assert!(matches!(
        decode_frame(&encode_input_frame(id(), &[]).unwrap()),
        Ok(Frame::Input { bytes: [], .. })
    ));
}
#[test]
fn snapshot_retains_unicode_bom_dimensions_and_borrow() {
    for text in ["", "日本語😀 e\u{301}", "\u{feff}\u{feff}text", "\0\r\n"] {
        let frame = encode_snapshot_frame(id(), u16::MAX, 1, text).unwrap();
        let Frame::Snapshot {
            pane_id,
            cols,
            rows,
            text: actual,
        } = decode_frame(&frame).unwrap()
        else {
            panic!("snapshot")
        };
        assert_eq!(pane_id, id());
        assert_eq!((cols, rows), (u16::MAX, 1));
        assert_eq!(actual, text);
        assert_eq!(actual.as_ptr(), frame[HEADER_BYTES + 4..].as_ptr());
    }
}
#[test]
fn every_incomplete_header_is_rejected() {
    let frame = encode_snapshot_frame(id(), 80, 24, "text").unwrap();
    for n in 0..HEADER_BYTES {
        assert_eq!(decode_frame(&frame[..n]), Err(DecodeError::TruncatedHeader));
    }
    for n in HEADER_BYTES..HEADER_BYTES + 4 {
        assert_eq!(
            decode_frame(&frame[..n]),
            Err(DecodeError::TruncatedSnapshotHeader)
        );
    }
}
#[test]
fn invalid_magic_version_type_nil_and_snapshot_are_rejected() {
    let valid = encode_snapshot_frame(id(), 80, 24, "text").unwrap();
    for (offset, value, error) in [
        (0, 0, DecodeError::InvalidMagic),
        (2, 2, DecodeError::UnsupportedVersion),
        (3, 0, DecodeError::UnknownType),
    ] {
        let mut frame = valid.clone();
        frame[offset] = value;
        assert_eq!(decode_frame(&frame), Err(error));
    }
    let mut frame = valid.clone();
    frame[4..HEADER_BYTES].fill(0);
    assert_eq!(decode_frame(&frame), Err(DecodeError::InvalidPaneId));
    let mut frame = valid.clone();
    frame[HEADER_BYTES..HEADER_BYTES + 2].fill(0);
    assert_eq!(decode_frame(&frame), Err(DecodeError::InvalidDimensions));
    let mut frame = valid;
    frame[HEADER_BYTES + 4] = 255;
    assert_eq!(decode_frame(&frame), Err(DecodeError::InvalidUtf8));
    assert_eq!(
        encode_input_frame(Uuid::nil(), &[]),
        Err(EncodeError::InvalidPaneId)
    );
    assert_eq!(
        encode_output_frame(Uuid::nil(), &[]),
        Err(EncodeError::InvalidPaneId)
    );
    assert_eq!(
        encode_snapshot_frame(Uuid::nil(), 1, 1, ""),
        Err(EncodeError::InvalidPaneId)
    );
    for (cols, rows) in [(0, 1), (1, 0), (0, 0)] {
        assert_eq!(
            encode_snapshot_frame(id(), cols, rows, ""),
            Err(EncodeError::InvalidDimensions)
        );
    }
}
#[test]
fn byte_budget_exact_and_over_for_all_kinds() {
    let raw = vec![0; MAX_FRAME_BYTES - HEADER_BYTES];
    for frame in [
        encode_input_frame(id(), &raw).unwrap(),
        encode_output_frame(id(), &raw).unwrap(),
    ] {
        assert_eq!(frame.len(), MAX_FRAME_BYTES);
        assert!(decode_frame(&frame).is_ok());
        let mut over = frame;
        over.push(0);
        assert_eq!(decode_frame(&over), Err(DecodeError::LimitExceeded));
    }
    let raw = vec![0; raw.len() + 1];
    assert_eq!(
        encode_input_frame(id(), &raw),
        Err(EncodeError::LimitExceeded)
    );
    assert_eq!(
        encode_output_frame(id(), &raw),
        Err(EncodeError::LimitExceeded)
    );
    let text = "x".repeat(MAX_FRAME_BYTES - HEADER_BYTES - 4);
    let frame = encode_snapshot_frame(id(), 1, 1, &text).unwrap();
    assert_eq!(frame.len(), MAX_FRAME_BYTES);
    assert!(decode_frame(&frame).is_ok());
    assert_eq!(
        encode_snapshot_frame(id(), 1, 1, &(text + "x")),
        Err(EncodeError::LimitExceeded)
    );
}
