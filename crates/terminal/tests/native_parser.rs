use alacritty_terminal::vte::ansi::{Attr, Handler, PrivateMode, Processor};
#[derive(Default)]
struct Trace {
    titles: Vec<Option<String>>,
    status: Vec<Vec<u8>>,
    modes: Vec<u16>,
    attributes: Vec<Attr>,
}
impl Handler for Trace {
    fn set_title(&mut self, value: Option<String>) {
        self.titles.push(value);
    }
    fn report_status(&mut self, value: &[u8]) {
        self.status.push(value.to_vec());
    }
    fn report_private_mode(&mut self, mode: PrivateMode) {
        self.modes.push(mode.raw());
    }
    fn terminal_attribute(&mut self, value: Attr) {
        self.attributes.push(value);
    }
}
#[test]
fn strings_commit_only_at_complete_terminators_and_cancel_recovers() {
    let mut parser: Processor = Processor::new();
    let mut t = Trace::default();
    parser.advance(&mut t, b"\x1b]2; title ;body \x1b");
    assert!(t.titles.is_empty());
    parser.advance(&mut t, b"\\");
    assert_eq!(t.titles, [Some(" title ;body ".into())]);
    parser.advance(&mut t, b"\x1bP$qm\x1b");
    assert!(t.status.is_empty());
    parser.advance(&mut t, b"\\");
    assert_eq!(t.status, [b"m".to_vec()]);
    parser.advance(
        &mut t,
        b"\x1b]2;discard\x18\x1bP$qbad\x1a\x1b]2;also-discard\x1b[5n\x1b]2;after\x07",
    );
    assert_eq!(t.status, [b"m".to_vec()]);
    assert_eq!(t.titles.last().unwrap(), &Some("after".into()));
    assert_eq!(t.titles.len(), 2);
}
#[test]
fn byte_and_field_overflow_discard_whole_osc_and_next_control_recovers() {
    let mut parser: Processor = Processor::new();
    let mut t = Trace::default();
    parser.advance(
        &mut t,
        format!("\x1b]2;{}\x07", "x".repeat(64 * 1024)).as_bytes(),
    );
    assert!(t.titles.is_empty());
    parser.advance(
        &mut t,
        format!("\x1b]2;{}end\x1b\\", "x;".repeat(16)).as_bytes(),
    );
    assert!(t.titles.is_empty());
    parser.advance(&mut t, "\x1b]2;正常\x07".as_bytes());
    assert_eq!(t.titles, [Some("正常".into())]);
}
#[test]
fn bounded_ascii_status_keys_and_split_unicode_use_the_native_path() {
    let input = format!(
        "\x1bP$q{}\x1b\\\x1bP$qm✅\x1b\\\x1bP$qcancel\x18\x1bP$qm\x1b\\\x1b]2;日本語\x07",
        "x".repeat(17)
    );
    let mut whole: Processor = Processor::new();
    let mut a = Trace::default();
    whole.advance(&mut a, input.as_bytes());
    let mut split: Processor = Processor::new();
    let mut b = Trace::default();
    for byte in input.as_bytes() {
        split.advance(&mut b, &[*byte]);
    }
    assert_eq!(a.status, [b"m".to_vec()]);
    assert_eq!(a.status, b.status);
    assert_eq!(a.titles, b.titles);
    assert_eq!(a.titles, [Some("日本語".into())]);
}
#[test]
fn native_parameters_saturate_without_wrap_and_normal_attributes_are_available() {
    let mut parser: Processor = Processor::new();
    let mut t = Trace::default();
    parser.advance(&mut t, b"\x1b[?65536$p\x1b[1;5;6;21;53;55;25m");
    assert_eq!(t.modes, [u16::MAX]);
    assert_eq!(
        t.attributes,
        [
            Attr::Bold,
            Attr::BlinkSlow,
            Attr::BlinkFast,
            Attr::CancelBold,
            Attr::Overline,
            Attr::CancelOverline,
            Attr::CancelBlink
        ]
    );
}
