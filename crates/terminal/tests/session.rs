use sodashitsu_terminal::{Config, Error, Limits, Session};

#[test]
fn effective_dimensions_are_checked_before_allocation_and_resize() {
    let mut config = Config {
        cols: 1,
        rows: 2,
        scrollback: 0,
        ..Config::default()
    };
    config.limits.allocated_cells = 7;
    assert!(matches!(Session::new(config), Err(Error::CellBudget)));
    config.limits.allocated_cells = 8;
    let mut s = Session::new(config).unwrap();
    assert_eq!(s.dimensions(), (2, 2));
    s.write("漢").unwrap();
    assert_eq!(s.resize(1, 2), Ok(()));
    assert_eq!(s.resize(1, 3), Err(Error::CellBudget));
    assert_eq!(s.dimensions(), (2, 2));
    for (cols, rows) in [(0, 2), (2, 0), (4097, 1), (1, usize::MAX), (4096, 4096)] {
        assert_eq!(s.resize(cols, rows), Err(Error::Dimensions));
    }
}

#[test]
fn real_query_overflow_requires_reset_and_never_opens_host_services() {
    let mut s = Session::new(Config::default()).unwrap();
    s.write("abc\x1b[6n").unwrap();
    assert_eq!(s.take_native_responses(), ["\x1b[1;4R"]);
    assert_eq!(s.write(&"\x1b[6n".repeat(1025)), Err(Error::Poisoned));
    assert_eq!(s.take_native_responses().len(), 1024);
    assert_eq!(s.write(""), Err(Error::Poisoned));
    assert_eq!(s.resize(80, 24), Err(Error::Poisoned));
    s.reset();
    assert!(!s.is_poisoned());
    s.write("\x1b[6n").unwrap();
    assert_eq!(s.take_native_responses(), ["\x1b[1;1R"]);
}

#[test]
fn all_configuration_limits_are_checked() {
    for limits in [
        Limits {
            input_bytes: 0,
            ..Limits::default()
        },
        Limits {
            operations: 1_000_001,
            ..Limits::default()
        },
        Limits {
            allocated_cells: 48_000_001,
            ..Limits::default()
        },
    ] {
        assert!(matches!(
            Session::new(Config {
                limits,
                ..Config::default()
            }),
            Err(Error::InvalidLimits)
        ));
    }
    assert!(matches!(
        Session::new(Config {
            scrollback: 10_001,
            ..Config::default()
        }),
        Err(Error::HistoryLimit)
    ));
}

fn full_state(s: &Session) -> impl std::fmt::Debug + PartialEq + use<> {
    let v = s.view();
    let buffers = [v.normal(), v.alternate()].map(|b| {
        (
            b.cursor(),
            b.history_lines(),
            b.line_range()
                .map(|y| {
                    (
                        b.wrapped(y),
                        b.wrapped_from_previous(y),
                        (0..b.columns())
                            .map(|x| b.cell(y, x).unwrap().to_owned())
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>(),
        )
    });
    (s.dimensions(), v.native_mode_bits(), buffers)
}

#[test]
fn checkpoint_is_immutable_and_replays_both_buffers_history_and_pending_parser() {
    let config = Config {
        cols: 8,
        rows: 3,
        scrollback: 8,
        ..Config::default()
    };
    let mut original = Session::new(config).unwrap();
    original.write("old\r\n1\r\n2\r\n3\r\n4\x1b[31m紅\x1b[?1049halt\x1b]8;;https://example.test\x1b\\link\x1b[3").unwrap();
    let checkpoint = original.checkpoint().unwrap();
    let state = full_state(&original);
    original.write("2mchanged").unwrap();
    original.resize(10, 4).unwrap();
    let mut restored = Session::restore(&checkpoint).unwrap();
    assert_eq!(full_state(&restored), state);
    let mut another = Session::restore(&checkpoint).unwrap();
    for input in ["2m追記", "\x1b[?1049l", "\r\nback\x1b[6n"] {
        restored.write(input).unwrap();
        another.write(input).unwrap();
        assert_eq!(full_state(&restored), full_state(&another));
    }
    assert_eq!(
        restored.take_native_responses(),
        another.take_native_responses()
    );
    assert!(restored.view().normal().history_lines() > 0);
    assert!(restored.view().normal().cell(-100, 0).is_none());
    assert!(restored.view().normal().cell(0, 100).is_none());
    restored.reset();
    assert_eq!(restored.dimensions(), (8, 3));
    assert_eq!(restored.view().active().cursor(), (0, 0));
}

#[test]
fn restore_drains_replay_replies_and_reinstates_only_pending_responses() {
    let mut s = Session::new(Config::default()).unwrap();
    for _ in 0..8 {
        s.write(&"\x1b[6n".repeat(500)).unwrap();
        assert_eq!(s.take_native_responses().len(), 500);
    }
    s.write("X\x1b[6n").unwrap();
    let checkpoint = s.checkpoint().unwrap();
    let mut restored = Session::restore(&checkpoint).unwrap();
    assert_eq!(restored.take_native_responses(), ["\x1b[1;2R"]);
    assert_eq!(s.take_native_responses(), ["\x1b[1;2R"]);
    assert_eq!(full_state(&s), full_state(&restored));
    assert_eq!(s.operation_count(), restored.operation_count());
    assert_eq!(s.accepted_input_bytes(), restored.accepted_input_bytes());
    s.write(&"\x1b[6n".repeat(1025)).unwrap_err();
    assert!(matches!(s.checkpoint(), Err(Error::Poisoned)));
}

#[test]
fn projection_rejects_shared_link_amplification_without_changing_state() {
    let mut s = Session::new(Config {
        cols: 64,
        rows: 2,
        scrollback: 0,
        ..Config::default()
    })
    .unwrap();
    let link = "x".repeat(300_000);
    s.write(&format!(
        "\x1b]8;;https://example.test/{link}\x1b\\{}",
        "a".repeat(64)
    ))
    .unwrap();
    assert!(matches!(
        s.view().projection(),
        Err(Error::ObservationBudget)
    ));
    assert_eq!(s.view().active().cursor(), (64, 0));
    assert!(s.checkpoint().is_ok());
    s.reset();
    assert!(s.view().projection().is_ok());
}

#[test]
fn compatible_attributes_and_row_state_survive_partial_checkpoint() {
    let mut s = Session::new(Config {
        cols: 8,
        rows: 3,
        scrollback: 8,
        ..Config::default()
    })
    .unwrap();
    s.write("\x1b[5;53mabcdefghi\x1b[?45").unwrap();
    assert_eq!(s.view().active().wrapped_from_previous(1), Some(true));
    assert_eq!(s.view().active().wrapped_from_previous(-1), None);
    assert_eq!(s.view().active().wrapped_from_previous(3), None);
    let a = s.view().active().cell(0, 0).unwrap().attributes();
    assert!(a.blink && a.overline);
    let checkpoint = s.checkpoint().unwrap();
    let mut restored = Session::restore(&checkpoint).unwrap();
    for text in [
        "h\x1b[2;1H\x08",
        "\x1b[25;55mX",
        "\x1b]8;;https://example.test\x1b\\L",
        "\x1b[!p",
    ] {
        s.write(text).unwrap();
        restored.write(text).unwrap();
        assert_eq!(full_state(&s), full_state(&restored));
    }
    let linked = s.view().active().cell(0, 0).unwrap();
    // Locate the link rather than depending on its cursor location after soft reset.
    let link = s.view().active();
    assert!(
        (0..link.rows() as i32).any(|y| (0..link.columns()).any(|x| {
            let c = link.cell(y, x).unwrap();
            c.hyperlink().is_some() && c.attributes().underline
        }))
    );
    assert!(linked.attributes().blink && linked.attributes().overline);
    s.reset();
    s.write("\x1b[5;53mZ").unwrap();
    let a = s.view().active().cell(0, 0).unwrap().attributes();
    assert!(a.blink && a.overline);
    assert_eq!(s.view().active().wrapped_from_previous(1), Some(false));
}
