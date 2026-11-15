use sodashitsu_terminal::{Config, Error, Limits, Session};
fn config() -> Config {
    Config {
        cols: 16,
        rows: 3,
        scrollback: 8,
        ..Config::default()
    }
}
#[test]
fn standard_unicode_combining_wide_and_current_emoji() {
    let mut s = Session::new(config()).unwrap();
    s.write("A😀🙂🫠B").unwrap();
    let b = s.view().active();
    assert_eq!(b.cursor(), (8, 0));
    assert_eq!(b.cell(0, 1).unwrap().text(), "😀");
    assert_eq!(b.cell(0, 1).unwrap().width(), 2);
    assert_eq!(b.cell(0, 2).unwrap().width(), 0);
    s.write("\r\ne\u{301}漢字").unwrap();
    let b = s.view().active();
    assert_eq!(b.cursor(), (5, 1));
    assert_eq!(b.cell(1, 0).unwrap().text(), "e\u{301}");
    assert_eq!(b.cell(1, 1).unwrap().width(), 2);
    s.write("\x1bcA😀🙂🫠B").unwrap();
    assert_eq!(s.view().active().cursor(), (8, 0));
    assert_eq!(
        std::mem::size_of::<alacritty_terminal::term::cell::Cell>(),
        16
    );
}
#[test]
fn split_input_and_resize_checkpoint_preserve_both_buffers() {
    let mut a = Session::new(config()).unwrap();
    let mut b = Session::new(config()).unwrap();
    let text = "e\u{301}漢字😀\r\n1\r\n2\r\n3\r\n4\x1b[?1049h\x1b[31;1malt\x1b[0m";
    a.write(text).unwrap();
    for c in text.chars() {
        b.write(c.encode_utf8(&mut [0; 4])).unwrap();
    }
    assert_eq!(
        a.view().projection().unwrap(),
        b.view().projection().unwrap()
    );
    a.resize(12, 4).unwrap();
    let mut restored = Session::restore(&a.checkpoint().unwrap()).unwrap();
    assert_eq!(
        a.view().projection().unwrap(),
        restored.view().projection().unwrap()
    );
    for s in [&mut a, &mut restored] {
        s.write("\x1b[?1049l").unwrap();
        assert!(s.view().normal().history_lines() > 0);
    }
    assert_eq!(
        a.view().projection().unwrap(),
        restored.view().projection().unwrap()
    );
}
#[test]
fn admission_rejections_leave_state_and_accounting_unchanged() {
    let mut s = Session::new(Config {
        limits: Limits {
            input_bytes: 8,
            operations: 2,
            allocated_cells: 300,
        },
        ..config()
    })
    .unwrap();
    s.write("漢").unwrap();
    let before = s.view().projection().unwrap();
    assert_eq!(s.write("123456"), Err(Error::InputBudget));
    assert_eq!(s.accepted_input_bytes(), 3);
    assert_eq!(s.view().projection().unwrap(), before);
    assert_eq!(s.resize(100, 10), Err(Error::CellBudget));
    assert_eq!(s.dimensions(), (16, 3));
    s.write("字").unwrap();
    assert_eq!(s.write("a"), Err(Error::OperationBudget));
    assert!(!s.is_poisoned());
}
