use sodashitsu_terminal::{
    Error, LiveConfig, LiveSession, QueryContext, ResponseRole,
    render::{
        Cursor, InputModes, PANE_BYTES, RenderBudget, RenderCache, RenderColor, RenderSnapshot,
        Shape, Underline,
    },
};
use std::{sync::Arc, time::Duration};
fn live() -> LiveSession {
    LiveSession::new(
        LiveConfig {
            cols: 12,
            rows: 3,
            scrollback: 8,
            ..LiveConfig::default()
        },
        QueryContext::default(),
        ResponseRole::Owner,
    )
    .unwrap()
}
fn verify(session: &LiveSession, snapshot: &RenderSnapshot) {
    assert_eq!((snapshot.cols, snapshot.rows), session.dimensions());
    let view = session.view();
    for (source, target) in [
        (view.normal(), &snapshot.normal),
        (view.alternate(), &snapshot.alternate),
    ] {
        assert_eq!(source.cursor(), target.cursor);
        assert_eq!(source.history_lines(), target.history);
        assert_eq!(source.line_range().len(), target.lines.len());
        for (y, row) in source.line_range().zip(&target.lines) {
            let mut offset = 0;
            assert_eq!(row.cells.len(), source.columns());
            for (x, &packed) in row.cells.iter().enumerate() {
                let expected = source.cell(y, x).unwrap();
                let n = (packed >> 2) as usize;
                assert_eq!(packed & 3, u16::from(expected.width()), "{y}:{x}");
                assert_eq!(&row.text[offset..offset + n], expected.text(), "{y}:{x}");
                offset += n;
            }
            assert_eq!(offset, row.text.len());
            assert_eq!(row.wrapped, source.wrapped(y).unwrap());
            assert_eq!(row.styles[0].column, 0);
        }
    }
}
#[test]
fn current_rows_cover_utf8_history_alt_resize_scroll_and_reset_without_a_journal() {
    let mut session = live();
    let mut cache = RenderCache::default();
    let input =
        "あe\u{301}🦀\r\n\x1b[31mred\x1b[0m\r\n3\r\n4\r\n5\x1b[?1049hALT\x1b[?1049l".as_bytes();
    for &byte in input {
        session.feed(&[byte]).unwrap();
        verify(&session, &cache.capture(&session).unwrap());
    }
    for (cols, rows) in [(6, 2), (19, 5), (4, 1), (12, 3)] {
        session.resize(cols, rows).unwrap();
        verify(&session, &cache.capture(&session).unwrap());
    }
    session
        .feed(b"\x1b[2;3r\x1b[2;1H\x1b[L\x1b[M\x1b[2J\x1b[3J")
        .unwrap();
    verify(&session, &cache.capture(&session).unwrap());
    session.reset();
    verify(&session, &cache.capture(&session).unwrap());
}
#[test]
fn unchanged_rows_share_arcs_palette_metadata_and_cursor_do_not_recopy_cells() {
    let mut session = live();
    let mut cache = RenderCache::default();
    let before = cache.capture(&session).unwrap();
    let same = cache.capture(&session).unwrap();
    assert!(before.same_display(&same));
    session
        .feed(b"\x1b]2;title\x07\x1b]4;1;rgb:11/22/33\x07\x1b[2;3H")
        .unwrap();
    let changed = cache.capture(&session).unwrap();
    assert!(!before.same_display(&changed));
    assert_eq!(changed.metadata.title, "title");
    assert_eq!(
        changed.palette,
        vec![(RenderColor::Indexed(1), [0x11, 0x22, 0x33])]
    );
    for (a, b) in before.normal.lines.iter().zip(&changed.normal.lines) {
        assert!(Arc::ptr_eq(a, b));
    }
    session.feed(b"Z").unwrap();
    let next = cache.capture(&session).unwrap();
    assert!(Arc::ptr_eq(&changed.normal.lines[0], &next.normal.lines[0]));
    assert!(!Arc::ptr_eq(
        &changed.normal.lines[1],
        &next.normal.lines[1]
    ));
    assert_eq!(before.normal.lines[1].text, "            ");
    assert_eq!(next.normal.lines[1].text, "  Z         ");
}
#[test]
fn styles_are_semantic_and_links_are_shared_per_span_not_per_cell() {
    let mut session = live();
    let mut cache = RenderCache::default();
    session.feed(b"\x1b[1;2;3;5;7;8;9;53;38;2;1;2;3;48;5;42;58;2;9;8;7;4:3m\x1b]8;;https://example.test/\x07abc\x1b]8;;\x07\x1b[0m").unwrap();
    let snap = cache.capture(&session).unwrap();
    let row = &snap.normal.lines[0];
    let span = &row.styles[0];
    let style = span.style;
    assert!(
        style.bold
            && style.dim
            && style.italic
            && style.blink
            && style.inverse
            && style.hidden
            && style.strikethrough
            && style.overline
    );
    assert_eq!(style.foreground, RenderColor::Rgb([1, 2, 3]));
    assert_eq!(style.background, RenderColor::Indexed(42));
    assert_eq!(style.underline_color, Some(RenderColor::Rgb([9, 8, 7])));
    assert_eq!(style.underline, Underline::Curly);
    assert_eq!(span.hyperlink.as_deref(), Some("https://example.test/"));
    assert_eq!(row.styles.len(), 2);
    assert_eq!(row.styles[1].column, 3);
    let json = serde_json::to_string(&snap).unwrap();
    assert!(
        !json.contains("native_flags") && !json.contains("charge") && !json.contains("maximum")
    );
    for (sequence, expected) in [
        ("4", Underline::Single),
        ("4:2", Underline::Double),
        ("4:4", Underline::Dotted),
        ("4:5", Underline::Dashed),
    ] {
        session
            .feed(format!("\x1b[H\x1b[{sequence}mX").as_bytes())
            .unwrap();
        assert_eq!(
            cache.capture(&session).unwrap().normal.lines[0].styles[0]
                .style
                .underline,
            expected
        );
    }
}
#[test]
fn native_cursor_input_modes_and_display_hints_are_complete_current_values() {
    let mut session = live();
    let mut cache = RenderCache::default();
    session.feed(b"\x1b[?1;1000;1002;1003;1004;1005;1006;2004h\x1b=\x1b[20h\x1b[6 q\x1b[?25l\x1b[>31u\x1b]7;file://localhost/tmp/render\x07\x1b]9;4;1;42\x07").unwrap();
    let snap = cache.capture(&session).unwrap();
    let i: &InputModes = &snap.input;
    assert!(i.application_cursor && i.application_keypad && i.bracketed_paste && i.focus_reporting);
    // Native mouse tracking modes are mutually exclusive; the last mode wins.
    assert!(i.mouse_motion && i.mouse_sgr && !i.mouse_utf8 && i.line_feed_new_line);
    assert!(
        i.disambiguate_escape_codes
            && i.report_event_types
            && i.report_alternate_keys
            && i.report_all_keys_as_escape
            && i.report_associated_text
    );
    assert_eq!(
        snap.cursor,
        Cursor {
            visible: false,
            shape: Shape::Beam,
            blinking: false
        }
    );
    assert_eq!(snap.metadata.cwd_uri.as_deref(), Some("file:///tmp/render"));
    assert_eq!(snap.metadata.progress.as_ref().unwrap().1, Some(42));
}
#[test]
fn snapshot_does_not_reset_pending_utf8_rep_or_synchronized_input() {
    let mut session = live();
    let mut cache = RenderCache::default();
    session.feed(b"X\x1b[2J\x1b[H").unwrap();
    let blank = cache.capture(&session).unwrap();
    assert_eq!(
        blank.normal.lines[blank.normal.history].text,
        "            "
    );
    session.feed(b"\x1b[3b\xe7\x95").unwrap();
    let middle = cache.capture(&session).unwrap();
    assert!(
        middle.normal.lines[middle.normal.history]
            .text
            .starts_with("XXX ")
    );
    session.feed(b"\x8c\x1b[?2026hFINAL").unwrap();
    let synchronized = cache.capture(&session).unwrap();
    assert!(
        synchronized.normal.lines[synchronized.normal.history]
            .text
            .starts_with("XXX界")
    );
    assert!(
        !synchronized.normal.lines[synchronized.normal.history]
            .text
            .contains("FINAL")
    );
    session
        .flush_expired(session.next_deadline().unwrap() + Duration::from_millis(1))
        .unwrap();
    let final_view = cache.capture(&session).unwrap();
    assert!(
        final_view.normal.lines[final_view.normal.history]
            .text
            .contains("FINAL")
    );
    session.feed(b"\x1b[?2026hEOF").unwrap();
    session.finish_input().unwrap();
    verify(&session, &cache.capture(&session).unwrap());
    assert!(
        blank.normal.lines[blank.normal.history]
            .text
            .chars()
            .all(|c| c == ' ')
    );
}
#[test]
fn global_budget_survives_cache_drop_until_last_snapshot_and_is_reusable_after_drop() {
    let session = live();
    let global = RenderBudget::new(PANE_BYTES);
    let mut cache = RenderCache::new(PANE_BYTES, global.clone());
    let snapshot = cache.capture(&session).unwrap();
    let bytes = snapshot.copied_bytes();
    assert_eq!(global.used(), bytes);
    let repeated = cache.capture(&session).unwrap();
    assert_eq!(global.used(), bytes);
    drop(repeated);
    drop(cache);
    assert_eq!(global.used(), bytes);
    drop(snapshot);
    assert_eq!(global.used(), 0);
    let limited = RenderBudget::new(bytes + 256);
    let mut first = RenderCache::new(PANE_BYTES, limited.clone());
    let held = first.capture(&session).unwrap();
    drop(first);
    let other = live();
    let mut second = RenderCache::new(PANE_BYTES, limited.clone());
    assert!(matches!(
        second.capture(&other),
        Err(Error::ObservationBudget)
    ));
    assert_eq!(limited.used(), bytes);
    drop(held);
    assert_eq!(limited.used(), 0);
    let next = second.capture(&other).unwrap();
    verify(&other, &next);
}
#[test]
fn failed_capture_releases_cached_rows_without_invalidating_the_published_snapshot() {
    let mut session = live();
    let bytes = RenderCache::default()
        .capture(&session)
        .unwrap()
        .copied_bytes();
    let budget = RenderBudget::new(bytes);
    let mut cache = RenderCache::new(PANE_BYTES, budget.clone());
    let previous = cache.capture(&session).unwrap();

    session.feed(b"modified").unwrap();
    assert!(matches!(
        cache.capture(&session),
        Err(Error::ObservationBudget)
    ));
    assert_eq!(cache.cached_rows(), 0);
    assert_eq!(budget.used(), bytes);
    assert!(!previous.normal.lines[0].text.contains("modified"));

    drop(previous);
    assert_eq!(budget.used(), 0);
    let current = cache.capture(&session).unwrap();
    assert!(current.normal.lines[0].text.contains("modified"));
    verify(&session, &current);
}
#[test]
fn observation_admission_is_independent_of_terminal_health_and_query_ownership() {
    let mut session = live();
    let global = RenderBudget::new(1);
    let mut cache = RenderCache::new(PANE_BYTES, global.clone());
    assert!(matches!(
        cache.capture(&session),
        Err(Error::ObservationBudget)
    ));
    assert_eq!(global.used(), 0);
    assert_eq!(cache.cached_rows(), 0);
    session.feed(b"OK\x1b[6n").unwrap();
    assert!(!session.is_poisoned());
    assert_eq!(session.take_responses(), vec!["\x1b[1;3R"]);
    let mut cache = RenderCache::new(1, RenderBudget::default());
    assert!(matches!(
        cache.capture(&session),
        Err(Error::ObservationBudget)
    ));
    assert!(!session.is_poisoned());
}
#[test]
fn cache_is_bounded_by_current_rows_and_does_not_retain_scrolled_output() {
    let mut session = live();
    let global = RenderBudget::default();
    let mut cache = RenderCache::new(PANE_BYTES, global.clone());
    for n in 0..1000 {
        session.feed(format!("\r\nrow {n}").as_bytes()).unwrap();
        let snapshot = cache.capture(&session).unwrap();
        verify(&session, &snapshot);
        assert_eq!(
            cache.cached_rows(),
            snapshot.normal.lines.len() + snapshot.alternate.lines.len()
        );
        assert!(cache.cached_rows() <= 14);
        assert_eq!(global.used(), snapshot.copied_bytes());
    }
    drop(cache);
    assert_eq!(global.used(), 0);
    assert_eq!(
        std::mem::size_of::<alacritty_terminal::term::cell::Cell>(),
        16
    );
}

#[test]
fn current_host_palette_and_admission_limits_follow_the_same_query_context_and_config() {
    use sodashitsu_terminal::Rgb;
    let mut terminal = live();
    let mut cache = RenderCache::default();
    let before = cache.capture(&terminal).unwrap();
    assert_eq!(before.host_palette.ansi.len(), 256);
    assert_eq!(before.limits.min_columns, 2);
    assert_eq!(before.limits.max_columns, 4096);
    assert_eq!(before.limits.max_rows, 4096);
    assert_eq!(before.limits.visible_cells, 1_000_000);
    assert_eq!(before.limits.allocated_cells, sodashitsu_terminal::LiveConfig::default().allocated_cells);
    assert_eq!(before.limits.scrollback, 8);
    let mut context = QueryContext::default();
    context.palette.foreground = Rgb { r: 1, g: 2, b: 3 };
    context.palette.ansi[42] = Rgb {
        r: 17,
        g: 34,
        b: 51,
    };
    terminal.update_context(context).unwrap();
    let after = cache.capture(&terminal).unwrap();
    assert_eq!(after.host_palette.foreground, [1, 2, 3]);
    assert_eq!(after.host_palette.ansi[42], [17, 34, 51]);
    assert!(!before.same_display(&after));
    assert!(Arc::ptr_eq(&before.normal.lines[0], &after.normal.lines[0]));
    terminal.feed(b"\x1b]10;?\x07\x1b]4;42;?\x07").unwrap();
    assert_eq!(
        terminal.take_responses(),
        vec![
            "\x1b]10;rgb:0101/0202/0303\x07",
            "\x1b]4;42;rgb:1111/2222/3333\x07"
        ]
    );
    let limits = &after.limits;
    for (cols, rows) in [(12, 3), (100, 10), (399, 10), (400, 100), (4096, 4096)] {
        let expected = (cols >= limits.min_columns
            && cols <= limits.max_columns
            && rows >= 1
            && rows <= limits.max_rows)
            && cols * rows <= limits.visible_cells
            && cols * (2 * rows + limits.scrollback) <= limits.allocated_cells;
        assert_eq!(terminal.validate_resize(cols, rows).is_ok(), expected);
    }
}

#[test]
fn partial_wide_cell_edits_project_blank_halves_without_invalid_column_pairs() {
    for operation in [
        b"\x1b[2G\x1b[X".as_slice(),
        b"\x1b[1G\x1b[X",
        b"\x1b[2G\x1b[P",
        b"\x1b[2G\x1b[@",
        b"\x1b[2G\x1b[K",
        b"\x1b[1G\x1b[1K",
    ] {
        let mut session = live();
        session.feed("界X".as_bytes()).unwrap();
        let mut cache = RenderCache::default();
        let before = cache.capture(&session).unwrap();
        session.feed(operation).unwrap();
        let after = cache.capture(&session).unwrap();
        let row = &after.normal.lines[after.normal.history];
        assert!(
            row.cells.iter().all(|cell| cell & 3 == 1),
            "{operation:?}: {:?}",
            row.cells
        );
        assert!(!row.text.contains('界'));
        assert!(
            before.normal.lines[before.normal.history]
                .text
                .starts_with("界X")
        );
    }
}

#[test]
fn current_row_metadata_distinguishes_wide_wrap_padding_from_real_space() {
    fn first(input: &str) -> (bool, bool) {
        let mut terminal = LiveSession::new(
            LiveConfig {
                cols: 4,
                rows: 2,
                scrollback: 8,
                ..LiveConfig::default()
            },
            QueryContext::default(),
            ResponseRole::Owner,
        )
        .unwrap();
        terminal.feed(input.as_bytes()).unwrap();
        let snapshot = RenderCache::default().capture(&terminal).unwrap();
        let row = &snapshot.normal.lines[0];
        (row.wrapped, row.wide_wrap_pad)
    }
    assert_eq!(first("abc界"), (true, true));
    assert_eq!(first("abc 界"), (true, false));
}
