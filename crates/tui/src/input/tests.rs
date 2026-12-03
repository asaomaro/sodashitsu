use super::*;

use super::test_modes as modes;

fn key(bytes: &[u8]) -> Action {
    Action::Key(bytes.to_vec())
}

#[test]
fn a_local_prefix_has_a_deadline_even_without_another_key() {
    let now = Instant::now();
    let mut decoder = Decoder::default();
    assert!(decoder.feed(&[PREFIX], true, now).is_empty());
    assert!(decoder.has_local_prefix());
    assert_eq!(decoder.deadline(), Some(now + PREFIX_WAIT));
    assert!(decoder.expire(now + PREFIX_WAIT).is_empty());
    assert!(!decoder.has_local_prefix());
    assert_eq!(decoder.deadline(), None);
}

#[test]
fn a_split_paste_opener_or_utf8_key_is_unfinished_input() {
    let now = Instant::now();
    let mut decoder = Decoder::default();
    assert!(decoder.feed(b"\x1b[20", true, now).is_empty());
    assert!(decoder.input_unfinished());
    assert!(decoder.feed(b"0~body", true, now).is_empty());
    assert!(decoder.input_unfinished());
    assert_eq!(
        decoder.feed(b"\x1b[201~", true, now),
        [Action::Paste(b"body".to_vec())]
    );
    assert!(!decoder.input_unfinished());

    let key_bytes = "日".as_bytes();
    assert!(decoder.feed(&key_bytes[..2], true, now).is_empty());
    assert!(decoder.input_unfinished());
    assert_eq!(decoder.feed(&key_bytes[2..], true, now), [key(key_bytes)]);
    assert!(!decoder.input_unfinished());

    assert!(decoder.feed(b"\x1b[20", false, now).is_empty());
    assert!(!decoder.input_unfinished());
}

#[test]
fn only_live_unwrapped_control_v_is_a_clipboard_request() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(&[CLIPBOARD_KEY], false, now).is_empty());
    assert_eq!(
        decoder.feed(b"a\x16b", true, now),
        [key(b"a"), Action::Clipboard, key(b"b")]
    );
    assert_eq!(
        decoder.feed(b"\x1b[200~\x16\x1b[201~", true, now),
        [Action::Paste(vec![CLIPBOARD_KEY])]
    );
}

#[test]
fn committed_text_control_keys_and_utf8_survive_split_reads() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    let text = "日";
    assert!(decoder.feed(&text.as_bytes()[..2], true, now).is_empty());
    assert_eq!(
        decoder.feed(
            &[text.as_bytes()[2], b'\r', b'\t', 127, 1, 3, 4, 21, 23],
            true,
            now
        ),
        vec![
            key(text.as_bytes()),
            key(b"\r"),
            key(b"\t"),
            key(&[127]),
            key(&[1]),
            key(&[3]),
            key(&[4]),
            key(&[21]),
            key(&[23])
        ],
    );
    assert_eq!(
        decoder.feed(&[0xf0, 0x9f, b'a'], true, now),
        vec![key(b"a")]
    );
}

#[test]
fn incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    let text = "夜".as_bytes();
    assert!(decoder.feed(&text[..2], false, now).is_empty());
    assert_eq!(decoder.feed(&[text[2], b'x'], true, now), vec![key(b"x")]);

    assert!(decoder.feed(b"\x1b[20", false, now).is_empty());
    assert!(decoder.feed(b"0~secret\x02q\x1b[201", true, now).is_empty());
    assert_eq!(decoder.feed(b"~y", true, now), vec![key(b"y")]);

    assert!(decoder.feed(&[PREFIX], false, now).is_empty());
    assert!(decoder.feed(&[PREFIX], true, now).is_empty());
    assert_eq!(decoder.feed(b"z", true, now), vec![key(b"z")]);
}

#[test]
fn waits_for_escape_and_sequences_then_routes_only_keys() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(b"\x1b", true, now).is_empty());
    assert_eq!(decoder.deadline(), Some(now + ESC_WAIT));
    assert!(decoder.expire(now + Duration::from_millis(24)).is_empty());
    assert_eq!(decoder.expire(now + ESC_WAIT), vec![key(b"\x1b")]);

    assert!(decoder.feed(b"\x1b[1;", true, now).is_empty());
    assert_eq!(decoder.deadline(), Some(now + SEQUENCE_WAIT));
    assert_eq!(
        decoder.feed(b"5A", true, now + Duration::from_millis(40)),
        vec![key(b"\x1b[1;5A")]
    );

    assert!(decoder.feed(b"\x1b[?25;", true, now).is_empty());
    assert_eq!(
        decoder.feed(
            b"2$y\x1b[I\x1b[<0;2;3M\x1b[M !!\x1b]11;rgb:00/00/00\x07A",
            true,
            now
        ),
        vec![key(b"A")]
    );
    assert!(decoder.feed(b"\x1b[?1049;", true, now).is_empty());
    assert_eq!(
        decoder.feed(b"2$yz", true, now + SEQUENCE_WAIT),
        vec![key(b"z")]
    );
}

#[test]
fn paste_is_literal_even_across_a_split_end_marker() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(b"\x1b[20", true, now).is_empty());
    assert!(decoder.feed(b"0~A\r\n\x02q\x1b[20", true, now).is_empty());
    let actions = decoder.feed(b"X\x1b[201~z", true, now);
    assert_eq!(
        actions,
        vec![Action::Paste(b"A\r\n\x02q\x1b[20X".to_vec()), key(b"z")]
    );

    assert!(decoder.feed(b"\x02", true, now).is_empty());
    assert_eq!(
        decoder.feed(b"\x02\x02q", true, now),
        vec![key(b"\x02"), Action::Quit]
    );
    assert!(decoder.feed(b"\x02", true, now).is_empty());
    assert_eq!(decoder.feed(b"q", true, now + PREFIX_WAIT), vec![key(b"q")]);
}

#[test]
fn encoding_uses_the_committed_pane_modes_and_a_single_paste_request() {
    let normal = modes(false, false, false);
    let application = modes(true, true, true);
    assert_eq!(key(b"\x1b[A").encode(&application), key(b"\x1bOA"));
    assert_eq!(key(b"\x1bOH").encode(&normal), key(b"\x1b[H"));
    assert_eq!(key(b"\x1b[4~").encode(&application), key(b"\x1bOF"));
    assert_eq!(key(b"\x1b[1;5A").encode(&application), key(b"\x1b[1;5A"));
    assert_eq!(key(b"\x1bOp").encode(&normal), key(b"0"));
    assert_eq!(key(b"\x1bOp").encode(&application), key(b"\x1bOp"));
    assert_eq!(
        Action::Paste(b"a\nb".to_vec()).encode(&normal),
        Action::Paste(b"a\nb".to_vec())
    );
    assert_eq!(
        Action::Paste(b"a\nb".to_vec()).encode(&application),
        Action::Paste(b"\x1b[200~a\nb\x1b[201~".to_vec())
    );

    let maximum_body = REQUEST_BYTES - BEGIN_PASTE.len() - END_PASTE.len();
    let maximum = Action::Paste(vec![b'x'; maximum_body]).encode(&application);
    assert!(matches!(maximum, Action::Paste(ref bytes) if bytes.len() == REQUEST_BYTES));
    assert_eq!(
        Action::Paste(vec![b'x'; maximum_body + 1]).encode(&application),
        Action::PasteLimit
    );
}

#[test]
fn oversized_paste_discards_the_entire_body_and_recovers_once() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(BEGIN_PASTE, true, now).is_empty());
    let full = vec![b'x'; REQUEST_BYTES];
    assert!(decoder.feed(&full, true, now).is_empty());
    assert!(decoder.feed(b"\x02q\x1b[20", true, now).is_empty());
    assert!(decoder.paste.as_ref().unwrap().body.is_none());
    assert_eq!(
        decoder.feed(b"1~c", true, now),
        vec![Action::PasteLimit, key(b"c")]
    );
}

#[test]
fn fragmented_terminal_string_replies_are_consumed_through_the_terminator() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(b"\x1b]", true, now).is_empty());
    assert!(decoder.feed(b"11;rgb:ff/ff", true, now).is_empty());
    assert!(decoder.feed(b"/ff\x1b", true, now).is_empty());
    assert_eq!(decoder.feed(b"\\q\x1bP1$r", true, now), vec![key(b"q")]);
    assert_eq!(decoder.feed(b"0m\x1b\\z", true, now), vec![key(b"z")]);
    assert!(decoder.feed(b"\x1b]", true, now).is_empty());
    assert_eq!(decoder.expire(now + ESC_WAIT), vec![key(b"\x1b]")]);
}

#[test]
fn ordinary_cursor_and_status_reports_are_not_keys() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(b"\x1b[12;", true, now).is_empty());
    assert_eq!(
        decoder.feed(b"34R\x1b[0n\x1b[8;24;80tx", true, now),
        vec![key(b"x")]
    );
}

#[test]
fn overlong_terminal_replies_discard_their_tails_without_buffering() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(b"\x1b[?", true, now).is_empty());
    for _ in 0..8 {
        assert!(decoder.feed(&[b'7'; MAX_SEQUENCE], true, now).is_empty());
        assert!(decoder.pending.len() < MAX_SEQUENCE);
    }
    assert_eq!(decoder.feed(b"cz", true, now), vec![key(b"z")]);
}

#[test]
fn delayed_reports_never_turn_into_pane_keys() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(b"\x1b[?25;", true, now).is_empty());
    let late = now + SEQUENCE_WAIT + Duration::from_millis(10);
    assert!(decoder.expire(late).is_empty());
    assert_eq!(decoder.feed(b"2$yx", true, late), vec![key(b"x")]);

    assert!(decoder.feed(b"\x1b[12;", true, late).is_empty());
    let later = late + SEQUENCE_WAIT + Duration::from_millis(10);
    assert!(decoder.expire(later).is_empty());
    assert_eq!(decoder.feed(b"34Ry", true, later), vec![key(b"y")]);
}

#[test]
fn delayed_paste_keeps_the_original_eligibility_and_its_body_boundary() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(b"\x1b[20", false, now).is_empty());
    let late = now + SEQUENCE_WAIT + Duration::from_millis(10);
    assert!(decoder.expire(late).is_empty());
    assert_eq!(
        decoder.feed(b"0~old\x02q\x1b[201~x", true, late),
        vec![key(b"x")]
    );

    assert!(decoder.feed(b"\x1b[200", true, late).is_empty());
    let later = late + SEQUENCE_WAIT + Duration::from_millis(10);
    assert!(decoder.expire(later).is_empty());
    assert_eq!(
        decoder.feed(b"~a\x02q\x1b[201~y", true, later),
        vec![Action::Paste(b"a\x02q".to_vec()), key(b"y")]
    );
}

#[test]
fn malformed_paste_has_no_transferable_body() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(b"\x1b[200~\xe3\x81", true, now).is_empty());
    let actions = decoder.feed(b"\xff\x1b[201~z", true, now);
    assert_eq!(actions, [Action::PasteInvalid, key(b"z")]);
}

#[test]
fn each_partial_paste_start_remains_blocked_at_activation_even_after_timeout() {
    for split in 1..BEGIN_PASTE.len() {
        let mut decoder = Decoder::default();
        let now = Instant::now();
        assert!(
            decoder.feed(&BEGIN_PASTE[..split], false, now).is_empty(),
            "split {split}"
        );
        let late = now + SEQUENCE_WAIT;
        assert!(decoder.expire(late).is_empty(), "split {split}");
        let mut remaining = BEGIN_PASTE[split..].to_vec();
        remaining.extend_from_slice(b"pre\x02q");
        remaining.extend_from_slice(END_PASTE);
        remaining.push(b'x');
        assert_eq!(
            decoder.feed(&remaining, true, late),
            vec![key(b"x")],
            "split {split}"
        );
    }
}

#[test]
fn even_the_two_byte_csi_introducer_can_hold_a_late_reply() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(b"\x1b", false, now).is_empty());
    assert!(decoder.expire(now + ESC_WAIT).is_empty());
    assert_eq!(
        decoder.feed(b"[A", true, now + ESC_WAIT),
        vec![key(b"["), key(b"A")]
    );

    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(b"\x1b[", true, now).is_empty());
    let late = now + ESC_WAIT + Duration::from_millis(10);
    assert!(decoder.expire(late).is_empty());
    assert_eq!(decoder.feed(b"?25;2$yx", true, late), vec![key(b"x")]);
    assert!(decoder.feed(b"\x1b", false, late).is_empty());
    let later = late + ESC_WAIT;
    assert!(decoder.expire(later).is_empty());
    assert_eq!(decoder.feed(b"[12;34Ry", true, later), vec![key(b"y")]);
}

#[test]
fn an_ambiguous_escape_probe_does_not_consume_new_bracket_text() {
    for (prefix, expected) in [
        (b"\x1b".as_slice(), vec![key(b"["), key(b"x")]),
        (b"\x1b[".as_slice(), vec![key(b"x")]),
    ] {
        let mut decoder = Decoder::default();
        let now = Instant::now();
        assert!(decoder.feed(prefix, false, now).is_empty());
        let late = now + ESC_WAIT;
        assert!(decoder.expire(late).is_empty());
        let new_text = if prefix.len() == 1 {
            b"[x".as_slice()
        } else {
            b"x".as_slice()
        };
        assert_eq!(decoder.feed(new_text, true, late), expected);
    }

    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(b"\x1b[", true, now).is_empty());
    assert!(decoder.expire(now + ESC_WAIT).is_empty());
    assert_eq!(
        decoder.feed(b"x", true, now + ESC_WAIT),
        vec![key(b"\x1b["), key(b"x")],
    );
}

#[test]
fn all_lowercase_bracket_text_survives_a_stale_escape_probe() {
    let mut examples: Vec<Vec<u8>> = (b'a'..=b'z').map(|letter| vec![b'[', letter]).collect();
    examples.extend([
        b"[4cats".to_vec(),
        b"[6notes".to_vec(),
        b"[5today".to_vec(),
        b"[?help".to_vec(),
        b"[>first".to_vec(),
        b"[<example".to_vec(),
    ]);
    for text in examples {
        let expected: Vec<_> = text.iter().map(|byte| key(&[*byte])).collect();
        for millis in [0, 24, 25, 26, 200] {
            for chunk_size in [1, text.len()] {
                let mut decoder = Decoder::default();
                let now = Instant::now();
                assert!(decoder.feed(b"\x1b", false, now).is_empty());
                let time = now + Duration::from_millis(millis);
                let actual: Vec<_> = text
                    .chunks(chunk_size)
                    .flat_map(|chunk| decoder.feed(chunk, true, time))
                    .collect();
                assert_eq!(
                    actual, expected,
                    "bare text {text:?}, {millis}ms, chunk {chunk_size}"
                );
            }
        }
    }
}

#[test]
fn string_reports_keep_every_split_across_activation() {
    for report in [
        b"\x1b]11;rgb:00/00/00\x07".as_slice(),
        b"\x1bP1$r0m\x1b\\".as_slice(),
        b"\x1b_Gi=1;OK\x1b\\".as_slice(),
    ] {
        for split in 1..report.len() {
            for millis in [0, 24, 25, 26, 200] {
                let mut decoder = Decoder::default();
                let now = Instant::now();
                assert!(decoder.feed(&report[..split], false, now).is_empty());
                let mut tail = report[split..].to_vec();
                tail.push(b'x');
                assert_eq!(
                    decoder.feed(&tail, true, now + Duration::from_millis(millis)),
                    vec![key(b"x")],
                    "report {report:?}, split {split}, delay {millis}ms",
                );
            }
        }
    }
}

#[test]
fn stale_escape_leaves_unrecognized_string_introducers_as_typing() {
    for text in [b"]ordinary".as_slice(), b"Ptext", b"_word", b"^caret"] {
        let expected: Vec<_> = text.iter().map(|byte| key(&[*byte])).collect();
        for ms in [24, 26] {
            let mut decoder = Decoder::default();
            let now = Instant::now();
            assert!(decoder.feed(b"\x1b", false, now).is_empty());
            let actual = decoder.feed(text, true, now + Duration::from_millis(ms));
            assert_eq!(actual, expected, "raw text {text:?}, delay {ms}ms");
        }
    }
}

#[test]
fn an_incomplete_csi_from_before_activation_keeps_later_plain_text() {
    for prefix in [b"\x1b[".as_slice(), b"\x1b[25", b"\x1b[?25;"] {
        for millis in [0, 24, 25, 149, 150, 200] {
            let mut decoder = Decoder::default();
            let now = Instant::now();
            assert!(decoder.feed(prefix, false, now).is_empty());
            assert_eq!(
                decoder.feed(b"xyz", true, now + Duration::from_millis(millis)),
                vec![key(b"x"), key(b"y"), key(b"z")]
            );
        }
    }
}

#[test]
fn an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit() {
    for text in [b"]123".as_slice(), b"P1", b"_Git", b"[", b"[123"] {
        let expected: Vec<_> = text.iter().map(|byte| key(&[*byte])).collect();
        let mut decoder = Decoder::default();
        let now = Instant::now();
        let after_ack = now + Duration::from_millis(200);
        assert!(decoder.feed(b"\x1b", false, now).is_empty());
        assert!(decoder.feed(text, true, after_ack).is_empty());
        assert_eq!(
            decoder.expire(after_ack + SEQUENCE_WAIT),
            expected,
            "{text:?}"
        );
        assert_eq!(
            decoder.feed(b"\x02q", true, after_ack + SEQUENCE_WAIT),
            vec![Action::Quit]
        );
    }
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(b"\x1b", false, now).is_empty());
    let after_ack = now + Duration::from_millis(200);
    assert!(decoder.feed(b"]123", true, after_ack).is_empty());
    assert!(
        decoder
            .feed(b"\x02q", true, after_ack + Duration::from_millis(1))
            .contains(&Action::Quit)
    );
}

#[test]
fn real_string_reports_can_still_complete_after_activation_in_separate_reads() {
    for (header, data) in [
        (b"]11;rgb:".as_slice(), b"00/00/00\x07x".as_slice()),
        (b"P1$r".as_slice(), b"0m\x1b\\x".as_slice()),
    ] {
        let mut decoder = Decoder::default();
        let now = Instant::now();
        let after_ack = now + Duration::from_millis(200);
        assert!(decoder.feed(b"\x1b", false, now).is_empty());
        assert!(decoder.feed(header, true, after_ack).is_empty());
        assert_eq!(
            decoder.feed(data, true, after_ack + Duration::from_millis(70)),
            vec![key(b"x")]
        );
    }
}

#[test]
fn another_typing_fragment_cannot_extend_the_ambiguous_control_deadline() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    let after_ack = now + Duration::from_millis(200);
    assert!(decoder.feed(b"\x1b", false, now).is_empty());
    assert!(decoder.feed(b"]", true, after_ack).is_empty());
    assert!(
        decoder
            .feed(
                b"1",
                true,
                after_ack + SEQUENCE_WAIT - Duration::from_millis(1)
            )
            .is_empty()
    );
    assert_eq!(
        decoder.expire(after_ack + SEQUENCE_WAIT),
        vec![key(b"]"), key(b"1")]
    );
}

#[test]
fn an_oversized_unconfirmed_string_releases_the_ordinary_bytes() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    let after_ack = now + Duration::from_millis(200);
    assert!(decoder.feed(b"\x1b", false, now).is_empty());
    let mut text = vec![b'1'; MAX_SEQUENCE * 2];
    text[0] = b']';
    let expected: Vec<_> = text.iter().map(|byte| key(&[*byte])).collect();
    assert_eq!(decoder.feed(&text, true, after_ack), expected);
    assert!(decoder.pending.len() < MAX_SEQUENCE);
}

#[test]
fn timing_out_an_activation_probe_preserves_a_split_utf8_character() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    let after_ack = now + Duration::from_millis(200);
    assert!(decoder.feed(b"\x1b", false, now).is_empty());
    assert!(decoder.feed(b"]1\xe3", true, after_ack).is_empty());
    let expiry = after_ack + SEQUENCE_WAIT;
    assert_eq!(decoder.expire(expiry), vec![key(b"]"), key(b"1")]);
    assert_eq!(
        decoder.feed(b"\x81\x82", true, expiry),
        vec![key("あ".as_bytes())]
    );
}

#[test]
fn cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert!(decoder.feed(b"\x02\t", false, now).is_empty());
    assert_eq!(
        decoder.feed(b"\x02\t\x02\x1b[Z", true, now),
        vec![Action::Cycle(Cycle::Next), Action::Cycle(Cycle::Previous)]
    );
    assert!(decoder.feed(b"\x1b[200~old\x02\t", true, now).is_empty());
    decoder.discard_input();
    assert_eq!(decoder.feed(b"\x02q\x1b[201~x", true, now), vec![key(b"x")]);
}

#[test]
fn extended_characters_use_ordinary_terminal_bytes_at_every_split() {
    let cases: &[(&[u8], &[u8])] = &[
        (b"\x1b[27;5;97~", b"\x01"),
        (b"\x1b[97;5u", b"\x01"),
        (b"\x1b[27;3;120~", b"\x1bx"),
        (b"\x1b[97;4u", b"\x1bA"),
        (b"\x1b[13;2u", b"\r"),
        (b"\x1b[9;2u", b"\x1b[Z"),
        (b"\x1b[8;5u", b"\x08"),
        (b"\x1b[127u", b"\x7f"),
        (b"\x1b[27;5;50~", b"\0"),
        (b"\x1b[27;5;51~", b"\x1b"),
        (b"\x1b[27;5;52~", b"\x1c"),
        (b"\x1b[27;5;53~", b"\x1d"),
        (b"\x1b[27;5;54~", b"\x1e"),
        (b"\x1b[27;5;55~", b"\x1f"),
        (b"\x1b[27;5;56~", b"\x7f"),
        (b"\x1b[47;5u", b"\x1f"),
        (b"\x1b[27;5;49~", b"1"),
        (b"\x1b[44;7u", b"\x1b,"),
        (b"\x1b[26085u", "日".as_bytes()),
    ];
    let now = Instant::now();
    for &(outer, inner) in cases {
        for split in 0..outer.len() {
            let mut decoder = Decoder::default();
            assert!(decoder.feed(&outer[..split], true, now).is_empty());
            assert_eq!(
                decoder.feed(&outer[split..], true, now),
                vec![key(inner)],
                "{outer:?} split at {split}"
            );
        }
    }
}

#[test]
fn extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    let invalid: &[&[u8]] = &[
        b"\x1b[?1u",
        b"\x1b[;5u",
        b"\x1b[:5u",
        b"\x1b[=1u",
        b"\x1b[97;0u",
        b"\x1b[97;17u",
        b"\x1b[97;5:3u",
        b"\x1b[97;5;1u",
        b"\x1b[27;5~",
        b"\x1b[27~",
        b"\x1b[27:5~",
        b"\x1b[27;5;97;42~",
        b"\x1b[27;5;55296~",
        b"\x1b[1114112u",
        b"\x1b[4294967296u",
        b"\x1b[0u",
        b"\x1b[129u",
        b"\x1b\x1b[98;5u",
    ];
    for &frame in invalid {
        let mut bytes = frame.to_vec();
        bytes.extend_from_slice(b"a\x1b[1;5A");
        assert_eq!(
            decoder.feed(&bytes, true, now),
            vec![key(b"a"), key(b"\x1b[1;5A")],
            "{frame:?}"
        );
    }
    assert_eq!(decoder.feed(b"\x1b[u", true, now), vec![key(b"\x1b[u")]);
}

#[test]
fn extended_characters_started_before_activation_are_discarded_as_units() {
    let cases: &[&[u8]] = &[
        b"\x1b[27;5;97~",
        b"\x1b[97;5u",
        b"\x1b[97;5:3u",
        b"\x1b[;5u",
        b"\x1b[=1u",
        b"\x1b[27~",
    ];
    let now = Instant::now();
    for &outer in cases {
        for split in 1..outer.len() {
            let mut decoder = Decoder::default();
            let mut remainder = outer[split..].to_vec();
            remainder.push(b'X');
            assert!(decoder.feed(&outer[..split], false, now).is_empty());
            assert_eq!(
                decoder.feed(&remainder, true, now),
                vec![key(b"X")],
                "{outer:?} split at {split}"
            );
        }
    }
}

#[test]
fn split_malformed_extended_input_is_discarded_before_the_next_key() {
    let now = Instant::now();
    for frame in [b"\x1b[;5u".as_slice(), b"\x1b[=1u", b"\x1b[27~"] {
        for split in 1..frame.len() {
            let mut decoder = Decoder::default();
            let mut rest = frame[split..].to_vec();
            rest.push(b'x');
            assert!(decoder.feed(&frame[..split], true, now).is_empty());
            assert_eq!(decoder.feed(&rest, true, now), vec![key(b"x")]);
        }
    }
}

#[test]
fn extended_local_chords_use_the_original_modifiers_and_input_boundary() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    assert_eq!(
        decoder.feed(b"\x1b[27;5;98~\x1b[9u\x1b[98;5u\x1b[9;2u", true, now),
        vec![Action::Cycle(Cycle::Next), Action::Cycle(Cycle::Previous)]
    );
    assert_eq!(
        decoder.feed(b"\x1b[27;5;118~\x1b[118;5u", true, now),
        vec![Action::Clipboard, Action::Clipboard]
    );
    assert_eq!(
        decoder.feed(b"\x1b[98;6uq\x1b[118;6u", true, now),
        vec![key(b"\x02"), key(b"q"), key(b"\x16")]
    );
    assert!(
        decoder
            .feed(b"\x1b[98;5u\x1b[9;4u\x1b[118;5u", false, now)
            .is_empty()
    );
    assert!(decoder.feed(b"\x1b[98;5u", false, now).is_empty());
    assert!(decoder.feed(b"\t", true, now).is_empty());
    assert_eq!(
        decoder.feed(b"\x1b[98;5u\x1b[113u", true, now),
        vec![Action::Quit]
    );
    assert!(decoder.feed(b"\x1b[98;5u", false, now).is_empty());
    assert_eq!(decoder.feed(b"q", false, now), vec![Action::Quit]);
}

#[test]
fn graph_window_extended_commands_are_not_folded_into_terminal_keys() {
    let mut decoder = Decoder::default();
    let now = Instant::now();
    decoder.set_overlay(Overlay::GraphWindow);
    assert_eq!(
        decoder.feed(b"\x1b[27;5;13~\x1b[27;3;27~", true, now),
        vec![
            Action::Window(WindowKey::ToTab),
            Action::Window(WindowKey::Close)
        ]
    );
    assert_eq!(
        decoder.feed(b"\x02g\x02\r", true, now),
        vec![
            Action::Window(WindowKey::Close),
            Action::Window(WindowKey::ToTab)
        ]
    );
    assert_eq!(decoder.feed(b"\r", true, now), vec![key(b"\r")]);
    assert_eq!(decoder.feed(b"\x1b[13;1u", true, now), vec![key(b"\r")]);
    decoder.set_overlay(Overlay::None);
    assert_eq!(decoder.feed(b"\x1b[13;5u", true, now), vec![key(b"\r")]);
}

#[test]
fn split_sgr_uses_the_epoch_at_its_first_escape() {
    use super::scrollback::DrawEpoch;
    let now = Instant::now();
    let mut decoder = Decoder::default();
    decoder.publish_mouse_frame(DrawEpoch(1));
    assert!(decoder.feed(b"\x1b[<0;", true, now).is_empty());
    decoder.invalidate_mouse_frame();
    decoder.publish_mouse_frame(DrawEpoch(2));
    assert!(decoder.feed(b"3;4M", true, now).is_empty());
    let events = decoder.feed(b"a\x1b[<0;3;4M\x1b[<0;3;4m", true, now);
    assert!(
        matches!(&events[..], [Action::Key(a), Action::Mouse(down), Action::Mouse(up)] if a == b"a" && down.epoch == DrawEpoch(2) && up.epoch == DrawEpoch(2))
    );
}

#[test]
fn tab_management_overlay_escape_and_paste_remain_distinct() {
    let now = Instant::now();
    let mut decoder = Decoder::default();
    decoder.set_overlay(Overlay::TabManagementClose);
    assert_eq!(
        decoder.feed(b"\x1b[200~y\x1b[201~", true, now),
        [Action::Paste(vec![b'y'])]
    );
    assert_eq!(
        decoder.feed(b"\r", true, now),
        [Action::TabManagement(TabManagementKey::Key(vec![b'\r']))]
    );
    assert!(decoder.feed(b"\x1b", true, now).is_empty());
    assert_eq!(
        decoder.expire(now + ESC_WAIT),
        [Action::TabManagement(TabManagementKey::Cancel)]
    );
    decoder.set_overlay(Overlay::TabManagementRename);
    assert_eq!(
        decoder.feed(b"\x03", true, now),
        [Action::TabManagement(TabManagementKey::Cancel)]
    );
    assert_eq!(decoder.feed(b"\x02c", true, now), []);
}
