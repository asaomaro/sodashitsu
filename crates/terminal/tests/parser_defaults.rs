use alacritty_terminal::vte::ansi::{Attr, Color, Handler, Processor, Rgb};

#[derive(Default)]
struct DefaultTrace(Vec<Attr>);
impl Handler for DefaultTrace {
    fn terminal_attribute(&mut self, attr: Attr) {
        self.0.push(attr);
    }
}

#[test]
fn default_optional_hooks_preserve_original_dispatch() {
    let mut parser: Processor = Processor::new();
    let mut trace = DefaultTrace::default();
    parser.advance(&mut trace, b"\x1b[1;5;6;21;53;55;25m\x1b[!p\x1b[5:9m");
    assert_eq!(
        trace.0,
        [
            Attr::Bold,
            Attr::BlinkSlow,
            Attr::BlinkFast,
            Attr::CancelBold,
            Attr::CancelBlink
        ]
    );
}

#[derive(Default)]
struct HookTrace {
    groups: Vec<Vec<u16>>,
    attrs: Vec<Attr>,
    soft_resets: usize,
}
impl Handler for HookTrace {
    fn xterm_sgr(&mut self, params: &[u16]) -> bool {
        self.groups.push(params.to_vec());
        params == [5]
    }
    fn xterm_soft_reset(&mut self) {
        self.soft_resets += 1;
    }
    fn terminal_attribute(&mut self, attr: Attr) {
        self.attrs.push(attr);
    }
}

#[test]
fn color_arguments_are_consumed_by_original_iterator_and_hook_true_skips_default() {
    let mut parser: Processor = Processor::new();
    let mut trace = HookTrace::default();
    parser.advance(
        &mut trace,
        b"\x1b[38;5;53;48;2;5;53;55;38:2::53:5:55m\x1b[1;5;25m\x1b[!p",
    );
    assert_eq!(
        trace.groups,
        [
            vec![38],
            vec![48],
            vec![38, 2, 0, 53, 5, 55],
            vec![1],
            vec![5],
            vec![25]
        ]
    );
    assert_eq!(
        trace.attrs,
        [
            Attr::Foreground(Color::Indexed(53)),
            Attr::Background(Color::Spec(Rgb { r: 5, g: 53, b: 55 })),
            Attr::Foreground(Color::Spec(Rgb { r: 53, g: 5, b: 55 })),
            Attr::Bold,
            Attr::CancelBlink
        ]
    );
    assert_eq!(trace.soft_resets, 1);
}

#[derive(Default)]
struct ControlTrace {
    handled: bool,
    c0: usize,
    linefeeds: usize,
    newlines: usize,
}
impl Handler for ControlTrace {
    fn xterm_c0_linefeed(&mut self) -> bool {
        self.c0 += 1;
        self.handled
    }
    fn linefeed(&mut self) {
        self.linefeeds += 1;
    }
    fn newline(&mut self) {
        self.newlines += 1;
    }
}
#[test]
fn c0_hook_keeps_default_linefeed_dispatch_and_never_intercepts_ind() {
    for handled in [false, true] {
        let mut trace = ControlTrace {
            handled,
            ..ControlTrace::default()
        };
        let mut p: Processor = Processor::new();
        p.advance(&mut trace, b"\n\x0b\x0c\x1bD");
        assert_eq!(trace.c0, 3);
        assert_eq!(trace.linefeeds, if handled { 1 } else { 4 });
        assert_eq!(trace.newlines, 0);
    }
}
