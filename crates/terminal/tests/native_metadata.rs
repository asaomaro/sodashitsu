use sodashitsu_terminal::{
    Appearance, Config, CwdHint, Progress, ProgressHint, ProgressState, QueryContext, Session,
};
use std::path::Path;
#[test]
fn file_uri_hints_preserve_authority_and_reject_invalid_or_normalized_away_values() {
    let hint = CwdHint::from_uri("file://remote.example/tmp/a%20b").unwrap();
    assert_eq!(hint.uri(), "file://remote.example/tmp/a%20b");
    for input in [
        "file:relative",
        "https://example.test/x",
        " file:///tmp/x",
        "\u{feff}file:///tmp/x",
        "file:///tmp/x ",
        "file:///tmp/a\\b",
        "file:///tmp/%zz",
        "file:///tmp/%00",
        "file:///tmp/%C2%85",
        "file:///tmp/%ff",
        "file:///tmp/x?q=1",
        "file:///tmp/x#fragment",
        "file://u:p@host/path",
    ] {
        assert!(CwdHint::from_uri(input).is_err(), "{input:?}");
    }
    assert!(CwdHint::from_uri(&format!("file:///{}", "x".repeat(16 * 1024))).is_err());
    assert!(CwdHint::from_path(Path::new("relative")).is_err());
    assert!(!format!("{hint:?}").contains("remote.example"));
}
#[cfg(unix)]
#[test]
fn native_absolute_path_keeps_spaces_without_js_trim_or_filesystem_access() {
    let path = Path::new("/does-not-have-to-exist/ a ");
    let hint = CwdHint::from_path(path).unwrap();
    assert_eq!(hint.local_path().unwrap(), path);
    assert!(hint.uri().contains("%20a%20"));
    assert!(CwdHint::from_path(Path::new("/tmp/a\nb")).is_err());
}
#[test]
fn metadata_is_immutable_and_invalid_updates_preserve_previous_valid_values() {
    let mut s = Session::new(Config::default()).unwrap();
    s.write("\x1b]2; before \x07\x1b]7;file://host/tmp/a\x07\x1b]9;4;1;42\x07")
        .unwrap();
    let before = s.metadata();
    assert_eq!(before.title(), " before ");
    assert_eq!(before.cwd().unwrap().uri(), "file://host/tmp/a");
    assert_eq!(before.progress().unwrap().percent(), Some(42));
    s.write(&format!(
        "\x1b]2;{}\x07\x1b]7;https://invalid/\x07\x1b]9;4;1;101\x07",
        "a".repeat(4097)
    ))
    .unwrap();
    assert_eq!(s.metadata(), before);
    s.write("\x1b]2;after\x07\x1b]9;4;2\x07").unwrap();
    assert_eq!(before.title(), " before ");
    assert_eq!(s.metadata().title(), "after");
    assert_eq!(
        s.metadata().progress().unwrap().state(),
        ProgressState::Error
    );
    assert_eq!(s.metadata().progress().unwrap().percent(), None);
    s.write("\x1b]9;4;0\x07").unwrap();
    assert!(s.metadata().progress().is_none());
    assert!(!format!("{:?}", s.metadata()).contains("host/tmp/a"));
}
#[test]
fn progress_domain_is_strict_and_indeterminate_is_distinct_from_percent() {
    assert!(Progress::new(1, None).is_err());
    assert!(Progress::new(5, Some(1)).is_err());
    assert!(Progress::new(1, Some(101)).is_err());
    assert!(Progress::new(0, None).unwrap().is_none());
    assert_eq!(Progress::new(3, Some(50)).unwrap().unwrap().percent(), None);
    assert_eq!(
        Progress::new(4, None).unwrap().unwrap().state(),
        ProgressState::Paused
    );
}
#[test]
fn exact_osc_progress_hints_preserve_the_numeric_progress_contract() {
    let mut s = Session::new(Config::default()).unwrap();
    let hint = |session: &Session| session.metadata().into_observation_hints().1;
    assert_eq!(hint(&s), None);
    s.write("\x1b]9;4;1;42\x07").unwrap();
    for invalid in ["1;-2", "01;-1", "1;-01", "1;-\u{0085}1", "1;-1;0", "1"] {
        s.write(&format!("\x1b]9;4;{invalid}\x07")).unwrap();
        assert_eq!(hint(&s), None, "{invalid:?}");
        assert_eq!(s.metadata().progress().unwrap().percent(), Some(42));
    }
    s.write("\x1b]9;4;1;-1\x07").unwrap();
    assert_eq!(hint(&s), Some(ProgressHint::Active));
    assert_eq!(s.metadata().progress().unwrap().percent(), Some(42));
    s.write("\x1b]9;4;1;43\x07").unwrap();
    assert_eq!(hint(&s), None);
    assert_eq!(s.metadata().progress().unwrap().percent(), Some(43));
    s.write("\x1b]9;4;0;0\x07").unwrap();
    assert_eq!(hint(&s), Some(ProgressHint::Cleared));
    assert!(s.metadata().progress().is_none());
    s.write("\x1b]9;4;00;00\x07").unwrap();
    assert_eq!(hint(&s), None);
    assert!(s.metadata().progress().is_none());
    s.write("\x1b]9;4;1;-1\x1b\\\x1bc").unwrap();
    assert_eq!(hint(&s), None);
    assert!(s.metadata().progress().is_none());
}
#[test]
fn dropped_osc_controls_do_not_become_observation_hints_or_break_display() {
    let mut s = Session::new(Config::default()).unwrap();
    let hint = |session: &Session| session.metadata().into_observation_hints().1;
    s.write("\x1b]9;4;1;-\t1\x07").unwrap();
    assert_eq!(hint(&s), None);
    s.write("\x1b]9;4;1;4\x002\x07").unwrap();
    assert_eq!(s.metadata().progress().unwrap().percent(), Some(42));
    s.write("\x1b]9;4;0;\t0\x07").unwrap();
    assert!(s.metadata().progress().is_none());
    assert_eq!(hint(&s), None);
}
#[test]
fn pending_strings_context_and_unread_replies_restore_without_duplicates() {
    let initial = QueryContext {
        appearance: Some(Appearance::Dark),
        ..QueryContext::default()
    };
    let mut s = Session::new_with_context(Config::default(), initial).unwrap();
    s.write("X\x1b[6n\x1b[?2031h\x1b]2;pending\x1b").unwrap();
    let cp = s.checkpoint().unwrap();
    let mut restored = Session::restore(&cp).unwrap();
    assert_eq!(restored.metadata().title(), "");
    assert_eq!(restored.take_responses(), ["\x1b[1;2R"]);
    let mut original = Session::restore(&cp).unwrap();
    let mut next = initial;
    next.appearance = Some(Appearance::Light);
    for term in [&mut original, &mut restored] {
        term.take_responses();
        term.update_context(next).unwrap();
        term.write("\\\x1bP$qm\x1b").unwrap();
        assert_eq!(term.metadata().title(), "pending");
    }
    let mut a = Session::restore(&original.checkpoint().unwrap()).unwrap();
    a.write("\\").unwrap();
    original.write("\\").unwrap();
    assert_eq!(a.take_responses(), original.take_responses());
    assert_eq!(a.metadata(), original.metadata());
    original.reset();
    original.write("\x1b[?996n").unwrap();
    assert_eq!(original.take_responses(), ["\x1b[?997;1n"]);
}
#[test]
fn title_stack_is_bounded_and_extra_pops_do_not_change_the_oldest_kept_value() {
    let mut s = Session::new(Config::default()).unwrap();
    for i in 0..33 {
        s.write(&format!("\x1b]2;title-{i}\x07\x1b[22t")).unwrap();
    }
    for _ in 0..32 {
        s.write("\x1b[23t").unwrap();
    }
    assert_eq!(s.metadata().title(), "title-1");
    s.write("\x1b[23t").unwrap();
    assert_eq!(s.metadata().title(), "title-1");
}
