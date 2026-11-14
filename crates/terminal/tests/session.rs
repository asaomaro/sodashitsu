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
