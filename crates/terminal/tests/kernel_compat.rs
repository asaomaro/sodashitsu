use alacritty_terminal::{
    Term,
    event::VoidListener,
    grid::Dimensions,
    index::{Column, Line},
    term::{Config, TermDamage, TermMode, cell::Flags},
    vte::ansi::Processor,
};
struct Size(usize, usize);
impl Dimensions for Size {
    fn columns(&self) -> usize {
        self.0
    }
    fn screen_lines(&self) -> usize {
        self.1
    }
    fn total_lines(&self) -> usize {
        self.1
    }
}
fn term(enabled: bool) -> Term<VoidListener> {
    let mut t = Term::new(
        Config {
            scrolling_history: 8,
            ..Config::default()
        },
        &Size(8, 3),
        VoidListener,
    );
    if enabled {
        t.enable_xterm_compatibility();
    }
    t
}
fn run(input: &str, enabled: bool) -> Term<VoidListener> {
    let mut t = term(enabled);
    let mut p: Processor = Processor::new();
    p.advance(&mut t, input.as_bytes());
    t
}

#[test]
fn attributes_and_sgr21_extend_only_explicit_opt_in() {
    for enabled in [false, true] {
        let t = run("\x1b[1;5;53mA\x1b[21mB", enabled);
        let a = &t.grid()[Line(0)][Column(0)];
        let b = &t.grid()[Line(0)][Column(1)];
        assert!(a.flags().contains(Flags::BOLD));
        assert_eq!(a.flags().contains(Flags::BLINK), enabled);
        assert_eq!(a.flags().contains(Flags::OVERLINE), enabled);
        assert_eq!(b.flags().contains(Flags::BOLD), enabled);
        assert_eq!(b.flags().contains(Flags::DOUBLE_UNDERLINE), enabled);
    }
    let t = run("\x1b[5:9;53:2mA\x1b[6mB\x1b[25:1;55:1mC", true);
    for x in [0, 1] {
        assert!(
            t.grid()[Line(0)][Column(x)]
                .flags()
                .contains(Flags::BLINK | Flags::OVERLINE)
        );
    }
    assert!(
        !t.grid()[Line(0)][Column(2)]
            .flags()
            .intersects(Flags::BLINK | Flags::OVERLINE)
    );
}

#[test]
fn reverse_wrap_clears_marker_and_dirties_only_affected_rows() {
    let mut t = term(true);
    let mut p: Processor = Processor::new();
    p.advance(&mut t, b"0123456789\x1b[?45h\x1b[2;1H");
    assert!(
        t.grid()[Line(0)][Column(7)]
            .flags()
            .contains(Flags::WRAPLINE)
    );
    let _ = t.damage();
    t.reset_damage();
    p.advance(&mut t, b"\x08");
    assert_eq!(
        (t.grid().cursor.point.column.0, t.grid().cursor.point.line.0),
        (7, 0)
    );
    assert!(
        !t.grid()[Line(0)][Column(7)]
            .flags()
            .contains(Flags::WRAPLINE)
    );
    match t.damage() {
        TermDamage::Partial(rows) => {
            let rows = rows.collect::<Vec<_>>();
            assert_eq!(rows.len(), 2);
            assert_eq!((rows[0].line, rows[0].left, rows[0].right), (0, 7, 7));
            assert_eq!((rows[1].line, rows[1].left, rows[1].right), (1, 0, 0));
        }
        TermDamage::Full => panic!("backspace must not invalidate the full screen"),
    }
}

#[test]
fn reverse_wrap_respects_pending_wide_and_scroll_boundaries() {
    for (input, position) in [
        ("12345678\x1b[?45h\x08X", (7, 0)),
        ("12345678\x08X", (7, 0)),
        ("abcdefg漢Z\x1b[?45h\x1b[2;1H\x08X", (7, 0)),
        ("abcd\r\nef\x1b[?45h\x1b[2;1H\x08X", (1, 1)),
        (
            "0123456789abcdefghijkl\x1b[2;3r\x1b[?45h\x1b[2;1H\x08X",
            (1, 1),
        ),
    ] {
        let t = run(input, true);
        assert_eq!(
            (t.grid().cursor.point.column.0, t.grid().cursor.point.line.0),
            position,
            "{input:?}"
        );
    }
    let pending = run("12345678\x1b[?45h\x08X", true);
    assert!(pending.grid().cursor.input_needs_wrap);
    assert_eq!(pending.grid()[Line(0)][Column(7)].c, 'X');
    let ordinary = run("12345678\x08X", true);
    assert!(!ordinary.grid().cursor.input_needs_wrap);
    assert_eq!(ordinary.grid()[Line(0)][Column(6)].c, 'X');
    let t = run("0123456789\x1b[?45h\x1b[2;1H\x08X", false);
    assert_eq!(
        (t.grid().cursor.point.column.0, t.grid().cursor.point.line.0),
        (1, 1)
    );
}

#[test]
fn restore_preserves_current_extended_data_and_releases_pending_wrap() {
    for enabled in [false, true] {
        let t = run(
            "\x1b]8;;https://example.test/a\x1b\\A\x1b7\x1b]8;;https://example.test/b\x1b\\B\x1b8C",
            enabled,
        );
        assert_eq!(
            t.grid()[Line(0)][Column(1)].hyperlink().unwrap().uri(),
            if enabled {
                "https://example.test/b"
            } else {
                "https://example.test/a"
            }
        );
        let t = run("\x1b[5;53m12345678\x1b7\r\x1b[0mA\x1b8B", enabled);
        assert_eq!(
            t.grid()[Line(if enabled { 0 } else { 1 })][Column(if enabled { 7 } else { 0 })].c,
            'B'
        );
    }
    let t = run("\x1b7\x1b[2;3r\x1b[?6h\x1b8X", true);
    assert_eq!(t.grid().cursor.point.line, Line(1));
}

#[test]
fn decstr_preserves_screen_and_cursor_but_resets_state_ris_keeps_opt_in() {
    let mut t = term(true);
    let mut p: Processor = Processor::new();
    p.advance(&mut t, b"\x1b[1;5;53mA\x1b7\x1b[?45;1;2004h\x1b[!pB");
    assert_eq!(t.grid()[Line(0)][Column(0)].c, 'A');
    assert_eq!(t.grid()[Line(0)][Column(1)].c, 'B');
    assert!(
        !t.grid()[Line(0)][Column(1)]
            .flags()
            .intersects(Flags::BOLD | Flags::BLINK | Flags::OVERLINE)
    );
    assert!(
        !t.mode()
            .intersects(TermMode::REVERSE_WRAP | TermMode::APP_CURSOR | TermMode::BRACKETED_PASTE)
    );
    assert_eq!(t.grid().saved_cursor.point.column, Column(0));
    p.advance(&mut t, b"\x1bc\x1b[5;53mZ");
    assert!(
        t.grid()[Line(0)][Column(0)]
            .flags()
            .contains(Flags::BLINK | Flags::OVERLINE)
    );
    assert!(!t.mode().contains(TermMode::REVERSE_WRAP));
    let t = run("\x1b[1mA\x1b[!pB", false);
    assert!(t.grid()[Line(0)][Column(1)].flags().contains(Flags::BOLD));
}

#[test]
fn reverse_wrap_survives_previous_row_edits() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tools/compat/terminal/attributes-modes.json"
    ))
    .unwrap();
    for case in fixture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["name"].as_str().unwrap().starts_with("edge-"))
    {
        let mut t = term(true);
        let mut parser: Processor = Processor::new();
        for op in case["ops"].as_array().unwrap() {
            if let Some(input) = op["write"].as_str() {
                parser.advance(&mut t, input.as_bytes());
            }
            if let Some(size) = op["resize"].as_array() {
                t.resize_with_reflow(
                    Size(
                        size[0].as_u64().unwrap() as usize,
                        size[1].as_u64().unwrap() as usize,
                    ),
                    false,
                );
            }
        }
        let cursor = &t.grid().cursor;
        let actual = (
            cursor.point.column.0 + usize::from(cursor.input_needs_wrap),
            cursor.point.line.0 as usize,
        );
        let expected = &case["expected"]["state"]["active"];
        assert_eq!(
            actual,
            (
                expected["cursorX"].as_u64().unwrap() as usize,
                expected["cursorY"].as_u64().unwrap() as usize
            ),
            "{}",
            case["name"]
        );
    }
}
