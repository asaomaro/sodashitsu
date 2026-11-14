use alacritty_terminal::vte::{
    XtermParams,
    ansi::{Handler, Processor as NativeProcessor, StdSyncHandler},
};

type Processor = NativeProcessor<StdSyncHandler>;

type Parameters = Vec<(u32, Vec<i32>)>;
#[derive(Default, Debug)]
struct Trace {
    consume: bool,
    csi: Vec<(Parameters, Vec<u8>, char)>,
    osc: Vec<(Vec<u8>, bool, bool)>,
    dcs: Vec<(Vec<u8>, bool)>,
    native: Vec<String>,
}
impl Handler for Trace {
    fn xterm_csi(&mut self, p: &XtermParams, i: &[u8], a: char) -> bool {
        self.csi.push((
            p.iter().map(|p| (p.value, p.subparams.to_vec())).collect(),
            i.to_vec(),
            a,
        ));
        self.consume
    }
    fn xterm_osc(&mut self, raw: &[u8], success: bool, bell: bool) -> bool {
        self.osc.push((raw.to_vec(), success, bell));
        self.consume
    }
    fn xterm_dcs_start(&mut self, _: &XtermParams, i: &[u8], a: char) -> bool {
        self.consume && i == b"$" && a == 'q'
    }
    fn xterm_dcs_end(&mut self, raw: &[u8], success: bool) {
        self.dcs.push((raw.to_vec(), success));
    }
    fn identify_terminal(&mut self, i: Option<char>) {
        self.native.push(format!("identify {i:?}"));
    }
    fn set_title(&mut self, title: Option<String>) {
        self.native.push(format!("title {title:?}"));
    }
}

#[test]
fn native_constructor_and_false_hooks_keep_native_dispatch() {
    let input = format!(
        "\x1b[c\x1b]2;  title ;body  \x07\x1b]2;{}\x07\x1bZ",
        (0..24).map(|i| i.to_string()).collect::<Vec<_>>().join(";")
    );
    let mut native = Trace::default();
    Processor::new().advance(&mut native, input.as_bytes());
    assert!(native.csi.is_empty() && native.osc.is_empty() && native.dcs.is_empty());
    let mut opted = Trace::default();
    Processor::new_xterm().advance(&mut opted, input.as_bytes());
    assert_eq!(native.native, opted.native);
    assert_eq!(opted.csi.len(), 1);
    assert_eq!(opted.osc.len(), 2);
}

#[test]
fn complete_osc_and_selected_dcs_keep_delimiters_unicode_and_abort() {
    let body = (0..24).map(|i| i.to_string()).collect::<Vec<_>>().join(";");
    let input = format!(
        "\x1b]2;{body}\x07\x1b]2;中断\x18\x1bP$qm😀✅\x1b\\\x1bP$qcancel\x1a\x1bPother\x1b\\"
    );
    let mut whole = Trace {
        consume: true,
        ..Trace::default()
    };
    Processor::new_xterm().advance(&mut whole, input.as_bytes());
    let mut split = Trace {
        consume: true,
        ..Trace::default()
    };
    let mut parser = Processor::new_xterm();
    for ch in input.chars() {
        parser.advance(&mut split, ch.encode_utf8(&mut [0; 4]).as_bytes());
    }
    assert_eq!(whole.osc, split.osc);
    assert_eq!(whole.dcs, split.dcs);
    assert_eq!(
        whole.osc,
        [
            (format!("2;{body}").into_bytes(), true, true),
            ("2;中断".as_bytes().to_vec(), false, false)
        ]
    );
    assert_eq!(
        whole.dcs,
        [
            ("m😀✅".as_bytes().to_vec(), true),
            (b"cancel".to_vec(), false)
        ]
    );
    assert!(whole.native.is_empty());
}

#[test]
fn parameters_keep_u32_saturation_and_independent_main_sub_limits() {
    let subs = std::iter::repeat_n("", 33).collect::<Vec<_>>().join(":");
    let mains = std::iter::repeat_n("7", 33).collect::<Vec<_>>().join(";");
    let input = format!("\x1b[?65536;2147483648;25:1$p\x1b[1:{subs};99m\x1b[{mains}h");
    let mut trace = Trace {
        consume: true,
        ..Trace::default()
    };
    Processor::new_xterm().advance(&mut trace, input.as_bytes());
    assert_eq!(trace.csi.len(), 3);
    assert_eq!(
        trace.csi[0],
        (
            vec![(65536, vec![]), (i32::MAX as u32, vec![]), (25, vec![1])],
            b"?$".to_vec(),
            'p'
        )
    );
    assert_eq!(trace.csi[1].0, [(1, vec![-1; 32]), (99, vec![])]);
    assert_eq!(trace.csi[2].0, vec![(7, vec![]); 32]);
}
