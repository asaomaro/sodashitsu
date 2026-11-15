use sodashitsu_extension_host::logs::*;
fn collect(data: &[u8], chunk: usize) -> LogSnapshot {
    let mut log = LogBuffer::default();
    for bytes in data.chunks(chunk) {
        log.push(bytes).unwrap();
    }
    log.finish();
    log.snapshot()
}
#[test]
fn utf8_and_invalid_decoding_are_independent_of_chunks() {
    let mut data = "操舵室😀e\u{301}\u{feff}".as_bytes().to_vec();
    data.extend_from_slice(&[0xf0, 0x80, 0x80, b'A', 0xed, 0xa0, 0x80, 0xff, 0xe6, 0x93]);
    let expected = String::from_utf8_lossy(&data).to_string();
    for chunk in 1..=data.len() {
        assert_eq!(
            collect(&data, chunk).lines,
            vec![expected.clone()],
            "chunk {chunk}"
        );
    }
}
#[test]
fn controls_safe_display_empty_lines_and_tail() {
    let data = "\n\n\x1bsafe\u{202e}\r\t\0\ntail";
    for chunk in 1..=data.len() {
        assert_eq!(
            collect(data.as_bytes(), chunk).lines,
            vec!["", "", "?safe????", "tail"]
        );
    }
}
#[test]
fn long_unicode_lines_never_split_characters() {
    let data = "😀".repeat(1025) + "\n";
    for chunk in [1, 3, 257, 4096] {
        let snapshot = collect(data.as_bytes(), chunk);
        assert_eq!(snapshot.lines, vec!["😀".repeat(1024), "😀".into()]);
        assert!(snapshot.lines.iter().all(|s| s.len() <= LOG_LINE_BYTES));
    }
    let exact = "x".repeat(LOG_LINE_BYTES) + "\n\n";
    let snapshot = collect(exact.as_bytes(), LOG_CHUNK_BYTES);
    assert_eq!(
        snapshot.lines,
        vec!["x".repeat(LOG_LINE_BYTES), String::new()]
    );
}
#[test]
fn oversized_or_finished_push_does_not_mutate_and_debug_is_private() {
    let mut log = LogBuffer::default();
    log.push(b"private").unwrap();
    assert_eq!(
        log.push(&vec![b'x'; LOG_CHUNK_BYTES + 1]),
        Err(LogError::TooLarge)
    );
    assert_eq!(log.snapshot().lines, vec!["private"]);
    log.finish();
    assert_eq!(log.push(b"new"), Err(LogError::Finished));
    log.finish();
    assert_eq!(log.snapshot().lines, vec!["private"]);
    assert!(!format!("{log:?} {:?}", log.snapshot()).contains("private"));
}
#[test]
fn full_ring_tail_and_byte_capacities_are_bounded() {
    let mut log = LogBuffer::default();
    for _ in 0..300 {
        log.push(&vec![b'x'; LOG_LINE_BYTES]).unwrap();
    }
    log.push(b"tail").unwrap();
    let snapshot = log.snapshot();
    assert_eq!(snapshot.dropped, 100);
    assert_eq!(snapshot.lines.len(), 201);
    assert!(
        snapshot
            .lines
            .iter()
            .all(|s| s.len() <= LOG_LINE_BYTES && s.capacity() <= LOG_LINE_BYTES)
    );
    log.finish();
    let snapshot = log.snapshot();
    assert_eq!(snapshot.dropped, 101);
    assert_eq!(snapshot.lines.len(), 200);
    assert_eq!(snapshot.lines.last().unwrap(), "tail");
}
#[test]
fn pending_valid_prefix_waits_and_eof_replaces_once() {
    let mut log = LogBuffer::default();
    log.push(&[0xf0, 0x9f, 0x98]).unwrap();
    assert!(log.snapshot().lines.is_empty());
    log.push(&[0x80]).unwrap();
    assert_eq!(log.snapshot().lines, vec!["😀"]);
    log.push(&[0xe6, 0x93]).unwrap();
    log.finish();
    assert_eq!(log.snapshot().lines, vec!["😀�"]);
}
