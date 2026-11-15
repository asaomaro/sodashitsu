use sodashitsu_terminal::{Appearance, CellPixels, Config, QueryContext, Rgb, Session};
fn config() -> Config {
    Config {
        cols: 20,
        rows: 5,
        scrollback: 8,
        ..Config::default()
    }
}
#[test]
fn c0_newlines_follow_lnm_while_index_keeps_the_column() {
    for control in ['\n', '\u{000b}', '\u{000c}'] {
        let mut s = Session::new(config()).unwrap();
        s.write(&format!("\x1b[20hA{control}B")).unwrap();
        assert_eq!(s.view().active().cursor(), (1, 1));
        assert_eq!(s.view().active().cell(1, 0).unwrap().character(), 'B');
        s.write(&format!("\x1b[20l{control}C")).unwrap();
        assert_eq!(s.view().active().cursor(), (2, 2));
        assert_eq!(s.view().active().cell(2, 1).unwrap().character(), 'C');
        s.write("\x1b[20h\x1bDD").unwrap();
        assert_eq!(s.view().active().cursor(), (3, 3));
        assert_eq!(s.view().active().cell(3, 2).unwrap().character(), 'D');
    }
}
#[test]
fn erase_above_includes_first_row_when_cursor_is_on_second_row() {
    let mut s = Session::new(config()).unwrap();
    s.write("A\r\nB\x1b[1J").unwrap();
    let view = s.view();
    let active = view.active();
    assert_eq!(active.cursor(), (1, 1));
    assert_eq!(active.cell(0, 0).unwrap().character(), ' ');
    assert_eq!(active.cell(1, 0).unwrap().character(), ' ');
}
#[test]
fn native_device_status_modes_and_status_strings_read_actual_state() {
    let mut s = Session::new(config()).unwrap();
    s.write("ABC\x1b[5n\x1b[6n\x1b[?6n\x1b[?7$p").unwrap();
    assert_eq!(
        s.take_responses(),
        ["\x1b[0n", "\x1b[1;4R", "\x1b[?1;4R", "\x1b[?7;1$y"]
    );
    s.write("\x1b[2;4r\x1b[6 q\x1bP$qr\x1b\\\x1bP$q q\x1b\\\x1bP$qunknown\x1b\\")
        .unwrap();
    assert_eq!(
        s.take_responses(),
        ["\x1bP1$r2;4r\x1b\\", "\x1bP1$r6 q\x1b\\", "\x1bP0$r\x1b\\"]
    );
    s.write("\x1b[1;3;5;53;38;2;1;2;3mA\x1bP$qm\x1b\\").unwrap();
    let response = s.take_responses().pop().unwrap();
    let sgr = response
        .strip_prefix("\x1bP1$r")
        .unwrap()
        .strip_suffix("\x1b\\")
        .unwrap();
    let mut restored = Session::new(config()).unwrap();
    restored.write(&format!("\x1b[{sgr}B")).unwrap();
    let (x, y) = s.view().active().cursor();
    let actual = s
        .view()
        .active()
        .cell(y as i32, x - 1)
        .unwrap()
        .attributes();
    let replayed = restored.view().active().cell(0, 0).unwrap().attributes();
    assert_eq!(actual, replayed);
    assert!(actual.bold && actual.italic && actual.blink && actual.overline);
}
#[test]
fn real_pixel_metrics_use_wide_arithmetic_and_resize_tracks_geometry() {
    let mut s = Session::new(Config {
        cols: 1000,
        rows: 2,
        scrollback: 0,
        ..Config::default()
    })
    .unwrap();
    s.write("\x1b[14t\x1b[16t\x1b[?996n").unwrap();
    assert!(s.take_responses().is_empty());
    let context = QueryContext {
        cell_pixels: Some(CellPixels::new(100, 1000).unwrap()),
        ..QueryContext::default()
    };
    s.update_context(context).unwrap();
    s.write("\x1b[14t\x1b[16t\x1b[18t").unwrap();
    assert_eq!(
        s.take_responses(),
        ["\x1b[4;2000;100000t", "\x1b[6;1000;100t", "\x1b[8;2;1000t"]
    );
    s.resize(1001, 3).unwrap();
    s.write("\x1b[14t").unwrap();
    assert_eq!(s.take_responses(), ["\x1b[4;3000;100100t"]);
    assert!(CellPixels::new(0, 10).is_err());
    assert!(CellPixels::new(10, 0).is_err());
}
#[test]
fn color_queries_use_real_base_override_and_reset_without_invalid_black_fallback() {
    let mut context = QueryContext::default();
    context.palette.foreground = Rgb {
        r: 0x12,
        g: 0x34,
        b: 0x56,
    };
    let mut s = Session::new_with_context(config(), context).unwrap();
    s.write(
        "\x1b]10;?\x07\x1b]10;#abcdef\x07\x1b]10;?\x07\x1b]110\x07\x1b]10;invalid\x07\x1b]10;?\x07",
    )
    .unwrap();
    assert_eq!(
        s.take_responses(),
        [
            "\x1b]10;rgb:1212/3434/5656\x07",
            "\x1b]10;rgb:abab/cdcd/efef\x07",
            "\x1b]10;rgb:1212/3434/5656\x07"
        ]
    );
}
#[test]
fn palette_changes_notify_subscribed_owners_and_ris_keeps_only_host_context() {
    let mut context = QueryContext {
        appearance: Some(Appearance::Dark),
        ..QueryContext::default()
    };
    let mut s = Session::new_with_context(config(), context).unwrap();
    s.write("\x1b[?996n\x1b[?2031h").unwrap();
    assert_eq!(s.take_responses(), ["\x1b[?997;1n"]);
    context.appearance = Some(Appearance::Light);
    s.update_context(context).unwrap();
    assert_eq!(s.take_responses(), ["\x1b[?997;2n"]);
    let count = s.operation_count();
    s.update_context(context).unwrap();
    assert_eq!(count, s.operation_count());
    assert!(s.take_responses().is_empty());
    context.palette.foreground = Rgb { r: 1, g: 2, b: 3 };
    s.update_context(context).unwrap();
    assert_eq!(s.take_responses(), ["\x1b[?997;2n"]);
    s.write("\x1b]2;before\x07\x1b]9;4;1;20\x07\x1b[?2031$p\x1bc\x1b[?2031$p\x1b[?996n")
        .unwrap();
    assert_eq!(
        s.take_responses(),
        ["\x1b[?2031;1$y", "\x1b[?2031;2$y", "\x1b[?997;2n"]
    );
    assert_eq!(s.metadata().title(), "");
    assert!(s.metadata().progress().is_none());
    context.appearance = Some(Appearance::Dark);
    s.update_context(context).unwrap();
    assert!(s.take_responses().is_empty());
}
#[test]
fn utf8_c1_is_not_reprocessed_and_soft_reset_preserves_screen_hints_and_coordinates() {
    let mut s = Session::new(config()).unwrap();
    s.write("A\u{009b}31mB").unwrap();
    assert_eq!(s.view().active().cursor(), (5, 0));
    assert_eq!(
        s.view()
            .active()
            .cell(0, 0)
            .unwrap()
            .attributes()
            .foreground,
        s.view()
            .active()
            .cell(0, 4)
            .unwrap()
            .attributes()
            .foreground
    );
    s.reset();
    s.write("\x1b]2;before\x07\x1b[1;5;53mA\x1b[?1;2031h\x1b[!pB\x1b[?7$p")
        .unwrap();
    assert_eq!(s.take_responses(), ["\x1b[?7;2$y"]);
    assert_eq!(s.view().active().cursor(), (2, 0));
    assert_eq!(s.metadata().title(), "before");
    assert!(!s.view().application_cursor_keys());
    let a = s.view().active().cell(0, 0).unwrap().attributes();
    let b = s.view().active().cell(0, 1).unwrap().attributes();
    assert!(a.bold && a.blink && a.overline);
    assert!(!b.bold && !b.blink && !b.overline);
}
