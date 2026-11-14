use alacritty_terminal::{
    event::{Event, EventListener},
    grid::Dimensions,
    term::{
        Config, Term, TermMode,
        query::{MirrorEvent, MouseEncoding, MouseProtocol, QuerySnapshot},
    },
    vte::ansi::{Processor as NativeProcessor, StdSyncHandler, Timeout},
};
use std::sync::{Arc, Mutex};

type Parser = NativeProcessor<StdSyncHandler>;
struct Size;
impl Dimensions for Size {
    fn columns(&self) -> usize {
        8
    }
    fn screen_lines(&self) -> usize {
        4
    }
    fn total_lines(&self) -> usize {
        4
    }
}
#[derive(Default)]
struct Records {
    csi: Vec<(u32, Vec<u8>, char, QuerySnapshot)>,
    osc: Vec<Vec<u8>>,
    dcs: Vec<(Vec<u8>, bool, QuerySnapshot)>,
    notices: Vec<bool>,
    resets: usize,
    native: Vec<String>,
    native_titles: usize,
}
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Records>>);
impl EventListener for Log {
    fn send_event(&self, event: Event) {
        let mut log = self.0.lock().unwrap();
        match event {
            Event::PtyWrite(text) => log.native.push(text),
            Event::Title(_) => log.native_titles += 1,
            _ => (),
        }
    }
    fn send_mirror_event(&self, event: MirrorEvent<'_>) {
        let mut log = self.0.lock().unwrap();
        match event {
            MirrorEvent::Csi {
                params,
                intermediates,
                action,
                state,
            } => log.csi.push((
                params.iter().next().unwrap().value,
                intermediates.to_vec(),
                action,
                state,
            )),
            MirrorEvent::Osc { raw, success, .. } => {
                assert!(success);
                log.osc.push(raw.to_vec());
            }
            MirrorEvent::Dcs {
                raw,
                success,
                state,
            } => log.dcs.push((raw.to_vec(), success, state)),
            MirrorEvent::Mode2031(enable) => log.notices.push(enable),
            MirrorEvent::Reset => log.resets += 1,
        }
    }
}
fn setup(opted: bool) -> (Term<Log>, Parser, Log) {
    let log = Log::default();
    let mut term = Term::new(Config::default(), &Size, log.clone());
    let parser = if opted {
        term.enable_mirror_queries();
        Parser::new_xterm()
    } else {
        Parser::new()
    };
    (term, parser, log)
}

#[test]
fn query_events_replace_native_replies_and_title_stack_only_when_enabled() {
    let input = b"\x1b[c\x1b]2;  title ;body  \x07\x1b[22t\x1b[23t\x1bZ";
    let (mut native, mut p, log) = setup(false);
    p.advance(&mut native, input);
    assert_eq!(log.0.lock().unwrap().native.len(), 2);
    assert!(log.0.lock().unwrap().csi.is_empty());
    let (mut term, mut p, log) = setup(true);
    p.advance(&mut term, input);
    let r = log.0.lock().unwrap();
    assert!(r.native.is_empty());
    assert_eq!(r.native_titles, 0);
    assert_eq!(r.csi.len(), 3);
    assert_eq!(r.osc, [b"2;  title ;body  ".to_vec()]);
}

#[test]
fn full_parameters_and_pending_cursor_reach_the_listener_without_group_loss() {
    let (mut term, mut p, log) = setup(true);
    p.advance(&mut term, b"12345678\x1b[6n\x1b[?65536$p");
    let r = log.0.lock().unwrap();
    assert_eq!(r.csi[0].3.cursor_x, 8);
    assert_eq!(r.csi[1].0, 65536);
    drop(r);
    let group = format!(
        "\x1b[?{};2031h",
        std::iter::repeat_n("2004", 31)
            .collect::<Vec<_>>()
            .join(";")
    );
    p.advance(&mut term, group.as_bytes());
    assert!(term.mode().contains(TermMode::BRACKETED_PASTE));
    assert_eq!(log.0.lock().unwrap().notices, [true]);
    p.advance(&mut term, b"\x1b[?2031;2031h");
    assert_eq!(log.0.lock().unwrap().notices, [true, true]);
    let (mut other, mut p, log) = setup(true);
    let group = format!(
        "\x1b[?{};2031h",
        std::iter::repeat_n("2004", 32)
            .collect::<Vec<_>>()
            .join(";")
    );
    p.advance(&mut other, group.as_bytes());
    assert!(other.mode().contains(TermMode::BRACKETED_PASTE));
    assert!(log.0.lock().unwrap().notices.is_empty());
}

#[test]
fn source_options_mouse_sync_and_protection_follow_their_distinct_resets() {
    let (mut term, mut p, log) = setup(true);
    p.advance(
        &mut term,
        b"\x1b[20h\x1b[?12;1002;1006;2026h\x1b[?1002$p\x1b[!p\x1b[?1002$p\x1bc\x1b[?1002$pA\nB",
    );
    assert!(!p.sync_timeout().pending_timeout());
    let r = log.0.lock().unwrap();
    let first = r.csi[0].3;
    let soft = r.csi[1].3;
    let reset = r.csi[2].3;
    assert_eq!(
        (
            first.mouse,
            first.encoding,
            first.cursor_blink,
            first.convert_eol,
            first.synchronized
        ),
        (MouseProtocol::Drag, MouseEncoding::Sgr, true, true, true)
    );
    assert_eq!(
        (
            soft.mouse,
            soft.encoding,
            soft.cursor_blink,
            soft.convert_eol,
            soft.synchronized
        ),
        (MouseProtocol::Drag, MouseEncoding::Sgr, true, true, false)
    );
    assert_eq!(
        (
            reset.mouse,
            reset.encoding,
            reset.cursor_blink,
            reset.convert_eol,
            reset.synchronized
        ),
        (
            MouseProtocol::None,
            MouseEncoding::Default,
            true,
            true,
            false
        )
    );
    assert_eq!(r.resets, 1);
    drop(r);
    assert_eq!(term.grid().cursor.point.column.0, 1);
    assert_eq!(term.grid().cursor.point.line.0, 1);
    p.advance(
        &mut term,
        b"\x1b[1\"q\x1b7\x1b[0m\x1bP$q\"q\x1b\\\x1b8\x1bP$q\"q\x1b\\",
    );
    let r = log.0.lock().unwrap();
    assert!(!r.dcs[0].2.protected);
    assert!(r.dcs[1].2.protected);
}

#[test]
fn cancelled_osc_is_consumed_and_dcs_payload_keeps_utf8() {
    let (mut term, mut p, log) = setup(true);
    p.advance(
        &mut term,
        "\x1b]2;before\x07\x1b]2;cancel\x18\x1bP$qm✅\x1b\\\x1bP$qcancel\x1a".as_bytes(),
    );
    let r = log.0.lock().unwrap();
    assert_eq!(r.osc, [b"2;before".to_vec()]);
    assert_eq!(r.dcs[0].0, "m✅".as_bytes());
    assert!(r.dcs[0].1);
    assert!(!r.dcs[1].1);
    assert!(r.native.is_empty());
}

#[test]
fn unsetting_any_mouse_mode_clears_the_current_protocol_or_encoding() {
    let (mut term, mut p, log) = setup(true);
    p.advance(
        &mut term,
        b"\x1b[?1002h\x1b[?1000l\x1b[?1002$p\x1b[?1006h\x1b[?1016h\x1b[?1006l\x1b[?1016$p",
    );
    let r = log.0.lock().unwrap();
    assert_eq!(r.csi[0].3.mouse, MouseProtocol::None);
    assert!(!r.csi[0].3.mode.intersects(TermMode::MOUSE_MODE));
    assert_eq!(r.csi[1].3.encoding, MouseEncoding::Default);
    assert!(!r.csi[1].3.mode.contains(TermMode::SGR_MOUSE));
}

#[test]
fn identifier_only_osc_reaches_the_same_metadata_event_path() {
    let (mut term, mut p, log) = setup(true);
    p.advance(
        &mut term,
        b"\x1b]2;before\x07\x1b]2\x07\x1b]7;file:///tmp/before\x07\x1b]7\x07",
    );
    let r = log.0.lock().unwrap();
    assert_eq!(
        r.osc,
        [
            b"2;before".to_vec(),
            b"2".to_vec(),
            b"7;file:///tmp/before".to_vec(),
            b"7".to_vec()
        ]
    );
    assert_eq!(r.native_titles, 0);
}
