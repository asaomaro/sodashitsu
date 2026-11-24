use sodashitsu_terminal::{
    Appearance, Config, Error, LiveConfig, LiveSession, QueryContext, ResponseRole, Session,
};
use std::time::Duration;
fn config() -> LiveConfig {
    LiveConfig {
        cols: 12,
        rows: 3,
        scrollback: 8,
        ..LiveConfig::default()
    }
}
fn live(role: ResponseRole) -> LiveSession {
    LiveSession::new(config(), QueryContext::default(), role).unwrap()
}

#[cfg(target_os = "linux")]
#[test]
fn directory_reader_tracks_live_osc_without_treating_a_remote_uri_as_local() {
    let mut owner = live(ResponseRole::Owner);
    let reader = owner.cwd_reader();
    assert_eq!(reader.get(), None);
    owner
        .feed(b"\x1b]7;file:///tmp/live%20checkout\x07")
        .unwrap();
    assert_eq!(
        reader.get().unwrap().local_path().as_deref(),
        Some(std::path::Path::new("/tmp/live checkout")),
    );
    owner
        .feed(b"\x1b]7;file://remote.invalid/tmp/checkout\x07")
        .unwrap();
    assert_eq!(reader.get().unwrap().local_path(), None);
}
fn state(session: &LiveSession) -> impl std::fmt::Debug + PartialEq + use<> {
    let view = session.view();
    (
        view.native_mode_bits(),
        session.metadata(),
        [view.normal(), view.alternate()].map(|buffer| {
            (
                buffer.cursor(),
                buffer
                    .line_range()
                    .map(|y| {
                        (
                            (0..buffer.columns())
                                .map(|x| buffer.cell(y, x).unwrap().to_owned())
                                .collect::<Vec<_>>(),
                            buffer.wrapped(y),
                        )
                    })
                    .collect::<Vec<_>>(),
            )
        }),
    )
}
#[test]
fn raw_utf8_vt_and_metadata_are_invariant_across_every_byte_split() {
    let bytes="あe\u{301}🦀\r\n\x1b[31mcolour\x1b[0m\x1b]2;live title\x1b\\\x1b]7;file://localhost/tmp/live\x07\x1b[?1049hALT\x1b[?1049l\x1b[6n\x1bP$qm\x1b\\".as_bytes();
    let mut whole = live(ResponseRole::Owner);
    whole.feed(bytes).unwrap();
    let expected = state(&whole);
    let responses = whole.take_responses();
    for split in 0..=bytes.len() {
        let mut divided = live(ResponseRole::Owner);
        divided.feed(&bytes[..split]).unwrap();
        divided.feed(&bytes[split..]).unwrap();
        assert_eq!(state(&divided), expected, "byte split {split}");
        assert_eq!(divided.take_responses(), responses);
    }
    let mut divided = live(ResponseRole::Owner);
    for byte in bytes {
        divided.feed(std::slice::from_ref(byte)).unwrap();
    }
    assert_eq!(state(&divided), expected);
    assert_eq!(divided.take_responses(), responses);
    let mut finite = Session::new(Config {
        cols: 12,
        rows: 3,
        scrollback: 8,
        ..Config::default()
    })
    .unwrap();
    finite.write(std::str::from_utf8(bytes).unwrap()).unwrap();
    assert_eq!(
        whole.view().projection().unwrap(),
        finite.view().projection().unwrap()
    );
}
#[test]
fn invalid_utf8_recovers_without_resetting_the_stream_parser() {
    let bytes = b"A\xf0\x9f\x92\xa9\xff\xc2B\x1b[6n";
    let mut whole = live(ResponseRole::Owner);
    whole.feed(bytes).unwrap();
    let expected = state(&whole);
    let replies = whole.take_responses();
    for split in 0..=bytes.len() {
        let mut divided = live(ResponseRole::Owner);
        divided.feed(&bytes[..split]).unwrap();
        divided.feed(&bytes[split..]).unwrap();
        assert_eq!(state(&divided), expected);
        assert_eq!(divided.take_responses(), replies);
    }
    let text = (0..12)
        .map(|x| whole.view().active().cell(0, x).unwrap().text())
        .collect::<String>();
    assert!(text.contains('💩') && text.contains('B') && text.contains('�'));
}
#[test]
fn admission_resize_context_and_replica_keep_their_native_budgets() {
    let mut owner = live(ResponseRole::Owner);
    owner.feed(b"before").unwrap();
    let before = state(&owner);
    assert_eq!(owner.feed(&vec![b'x'; 8193]), Err(Error::ChunkBudget));
    assert_eq!(state(&owner), before);
    assert_eq!(owner.resize(4096, 4096), Err(Error::Dimensions));
    assert_eq!(state(&owner), before);
    owner.feed(b"\x1b[?2031h").unwrap();
    owner
        .update_context(QueryContext {
            appearance: Some(Appearance::Light),
            ..QueryContext::default()
        })
        .unwrap();
    assert!(!owner.take_responses().is_empty());
    owner.resize(14, 4).unwrap();
    owner.feed(b"\x1b[6n").unwrap();
    assert!(!owner.take_responses().is_empty());
    let mut replica = live(ResponseRole::Replica);
    for _ in 0..4 {
        replica.feed(&b"\x1b[5n".repeat(1000)).unwrap();
    }
    replica.feed(b"\x1b[?2031h").unwrap();
    replica
        .update_context(QueryContext {
            appearance: Some(Appearance::Light),
            ..QueryContext::default()
        })
        .unwrap();
    replica.resize(14, 4).unwrap();
    assert!(replica.take_responses().is_empty());
    assert!(!replica.is_poisoned());
    replica.reset();
    assert_eq!(replica.response_role(), ResponseRole::Replica);
    assert_eq!(replica.dimensions(), (12, 3));
}
#[test]
fn unbounded_combining_content_is_rejected_and_poison_is_sticky_for_all_roles() {
    for role in [ResponseRole::Owner, ResponseRole::Replica] {
        let mut session = live(role);
        session.feed(b"e").unwrap();
        session.feed("\u{301}".repeat(64).as_bytes()).unwrap();
        assert_eq!(
            session
                .view()
                .active()
                .cell(0, 0)
                .unwrap()
                .zero_width()
                .count(),
            64
        );
        assert_eq!(session.feed("\u{301}".as_bytes()), Err(Error::Poisoned));
        assert_eq!(
            session
                .view()
                .active()
                .cell(0, 0)
                .unwrap()
                .zero_width()
                .count(),
            64
        );
        assert_eq!(session.feed(b"after"), Err(Error::Poisoned));
        assert_eq!(session.resize(13, 3), Err(Error::Poisoned));
        session.take_responses();
        assert!(session.is_poisoned());
        session.reset();
        session.feed(b"ok").unwrap();
    }
    let mut finite = Session::new(Config::default()).unwrap();
    assert_eq!(
        finite.write(&format!("e{}", "\u{301}".repeat(65))),
        Err(Error::Poisoned)
    );
}
#[test]
fn synchronized_updates_flush_at_owner_deadline_even_without_another_byte() {
    let mut session = live(ResponseRole::Owner);
    session.feed(b"\x1b[?2026hvisible\x1b[6n").unwrap();
    let deadline = session.next_deadline().unwrap();
    assert!(
        !session
            .flush_expired(deadline - Duration::from_millis(1))
            .unwrap()
    );
    assert_eq!(session.view().active().cell(0, 0).unwrap().character(), ' ');
    assert!(session.flush_expired(deadline).unwrap());
    assert!(session.next_deadline().is_none());
    assert_eq!(session.view().active().cell(0, 0).unwrap().character(), 'v');
    assert_eq!(session.take_responses(), ["\x1b[1;8R"]);
    assert!(!session.flush_expired(deadline).unwrap());
}
#[test]
fn response_overflow_is_partial_poisoned_and_requires_explicit_reset() {
    let mut session = live(ResponseRole::Owner);
    assert_eq!(session.feed(&b"\x1b[5n".repeat(1500)), Err(Error::Poisoned));
    assert!(session.take_responses().len() <= 1024);
    assert!(session.is_poisoned());
    session.reset();
    session.feed(b"\x1b[5n").unwrap();
    assert_eq!(session.take_responses(), ["\x1b[0n"]);
}
