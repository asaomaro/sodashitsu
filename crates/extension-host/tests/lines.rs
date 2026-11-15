use sodashitsu_extension_host::lines::*;
fn read(data: &[u8], limit: usize, chunk: usize) -> Vec<LineItem> {
    let mut r = LineReader::new(limit).unwrap();
    let mut out = vec![];
    for bytes in data.chunks(chunk) {
        r.push(bytes);
        while let Some(item) = r.next_item() {
            out.push(item);
        }
        assert!(r.held_bytes() <= limit + 1);
    }
    out
}
#[test]
fn line_results_are_independent_of_every_chunk_size() {
    let data = b" \t\r\n{}\r\n\xef\xbb\xbf{}\n\xff\nlonger-than-limit\nlast\npartial";
    let expected = vec![
        LineItem::Line {
            text: "{}".into(),
            bytes: 2,
        },
        LineItem::Line {
            text: "\u{feff}{}".into(),
            bytes: 5,
        },
        LineItem::BadUtf8 { bytes: 1 },
        LineItem::TooLong { bytes: 9 },
        LineItem::Line {
            text: "last".into(),
            bytes: 4,
        },
    ];
    for chunk in 1..=data.len() {
        assert_eq!(read(data, 8, chunk), expected, "chunk {chunk}");
    }
    for split in 0..=data.len() {
        let mut r = LineReader::new(8).unwrap();
        r.push(&data[..split]);
        r.push(&data[split..]);
        let mut actual = vec![];
        while let Some(item) = r.next_item() {
            actual.push(item);
        }
        assert_eq!(actual, expected, "split {split}");
    }
}
#[test]
fn crlf_limit_unicode_and_bom_are_native() {
    for chunk in 1..=12 {
        assert_eq!(
            read(b"aaaa\r\naaaaa\n{}\n", 4, chunk),
            vec![
                LineItem::Line {
                    text: "aaaa".into(),
                    bytes: 4
                },
                LineItem::TooLong { bytes: 5 },
                LineItem::Line {
                    text: "{}".into(),
                    bytes: 2
                }
            ]
        );
        assert_eq!(
            read("😀\r\n操\n".as_bytes(), 4, chunk),
            vec![
                LineItem::Line {
                    text: "😀".into(),
                    bytes: 4
                },
                LineItem::Line {
                    text: "操".into(),
                    bytes: 3
                }
            ]
        );
    }
    assert_eq!(
        read(b"\xef\xbb\xbf{}\n", 5, 1),
        vec![LineItem::Line {
            text: "\u{feff}{}".into(),
            bytes: 5
        }]
    );
}
#[test]
fn overflow_once_before_lf_and_recovers_with_bounded_tail() {
    let mut r = LineReader::new(4).unwrap();
    r.push(b"aaaa\r");
    assert!(r.next_item().is_none());
    assert_eq!(r.held_bytes(), 5);
    r.push(b"x");
    assert_eq!(r.next_item(), Some(LineItem::TooLong { bytes: 5 }));
    assert_eq!(r.held_bytes(), 0);
    for _ in 0..100 {
        r.push(b"discarded");
        assert!(r.next_item().is_none());
        assert_eq!(r.held_bytes(), 0);
    }
    r.push(b"\n{}\n");
    assert_eq!(
        r.next_item(),
        Some(LineItem::Line {
            text: "{}".into(),
            bytes: 2
        })
    );
    assert!(r.next_item().is_none());
}
#[test]
fn exact_default_budget_and_constructor_limits() {
    assert!(matches!(LineReader::new(0), Err(LineError::InvalidLimit)));
    assert!(matches!(
        LineReader::new(DEFAULT_LINE_MAX_BYTES + 1),
        Err(LineError::InvalidLimit)
    ));
    assert!(matches!(
        LineReader::new(usize::MAX),
        Err(LineError::InvalidLimit)
    ));
    let mut data = vec![b'x'; DEFAULT_LINE_MAX_BYTES];
    data.extend_from_slice(b"\r\n");
    let mut r = LineReader::default();
    r.push(&data);
    assert!(matches!(r.next_item(),Some(LineItem::Line{bytes,..})if bytes==DEFAULT_LINE_MAX_BYTES));
    assert_eq!(r.held_bytes(), 0);
    data.insert(0, b'x');
    r.push(&data);
    assert_eq!(
        r.next_item(),
        Some(LineItem::TooLong {
            bytes: DEFAULT_LINE_MAX_BYTES + 1
        })
    );
    assert!(r.next_item().is_none());
}
#[test]
fn unfinished_utf8_is_only_decoded_after_a_complete_line() {
    let mut r = LineReader::default();
    r.push(&[0xe6, 0x93]);
    assert!(r.next_item().is_none());
    r.push(&[0x8d, 10, 0xff, 10]);
    assert_eq!(
        r.next_item(),
        Some(LineItem::Line {
            text: "操".into(),
            bytes: 3
        })
    );
    assert_eq!(r.next_item(), Some(LineItem::BadUtf8 { bytes: 1 }));
    r.push(b"incomplete");
    assert!(r.next_item().is_none());
    assert_eq!(r.held_bytes(), 10);
}
