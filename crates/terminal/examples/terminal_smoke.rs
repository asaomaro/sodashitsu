use sodashitsu_terminal::{
    Appearance, Config, CwdPlatform, HexColor, QueryContext, ResponseRole, Session, WidthProfile,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for (width, expected_x) in [(WidthProfile::Mirror6, 5), (WidthProfile::Replica11, 7)] {
        let mut s = Session::new(Config {
            cols: 16,
            rows: 3,
            scrollback: 8,
            width,
            ..Config::default()
        })?;
        s.write("A😀🙂🫠B")?;
        assert_eq!(s.view().active().cursor(), (expected_x, 0));
        s.write("\r\n1\r\n2\r\n3\r\n4\x1b[?1049halt")?;
        assert!(s.view().alternate_active());
        assert!(s.view().normal().history_lines() > 0);
        s.resize(12, 4)?;
        let checkpoint = s.checkpoint()?;
        let mut restored = Session::restore(&checkpoint)?;
        assert_eq!(s.view().projection()?, restored.view().projection()?);
        restored.write("\x1b[?1049l\x1b[6n")?;
        assert!(!restored.take_responses().is_empty());
        assert!(!restored.view().alternate_active());
        restored.reset();
        assert_eq!(restored.dimensions(), (16, 3));
        assert_eq!(restored.view().active().cursor(), (0, 0));
    }
    let mut s = Session::new(Config {
        cols: 8,
        rows: 3,
        scrollback: 8,
        ..Config::default()
    })?;
    s.write("\x1b[5;53mabcdefg漢Z\x1b[?45")?;
    assert_eq!(s.view().active().wrapped_from_previous(1), Some(true));
    let checkpoint = s.checkpoint()?;
    let mut restored = Session::restore(&checkpoint)?;
    for term in [&mut s, &mut restored] {
        term.write("h\x1b[2;1H\x08X")?;
        assert_eq!(term.view().active().cursor(), (7, 0));
        let attrs = term.view().active().cell(0, 6).unwrap().attributes();
        assert!(attrs.blink && attrs.overline);
        term.write("\x1b[25;55m\x1b]8;;https://example.test\x1b\\L")?;
        let attrs = term.view().active().cell(0, 7).unwrap().attributes();
        assert!(attrs.underline && !attrs.blink && !attrs.overline);
    }
    assert_eq!(s.view().projection()?, restored.view().projection()?);
    let mut context = QueryContext {
        cwd_platform: CwdPlatform::Posix,
        ..QueryContext::default()
    };
    context.palette.foreground = HexColor::from_source("#AaBbCc");
    let mut s = Session::new_with_context(
        Config {
            cols: 8,
            rows: 3,
            scrollback: 8,
            ..Config::default()
        },
        context,
    )?;
    s.write(
        "\x1b]2;before\x07\x1b]9;4;1;42\x07\x1b]7;file:///tmp/soda%20smoke\x07\x1b[?2031h\x1b]10;",
    )?;
    let mut restored = Session::restore(&s.checkpoint()?)?;
    context.palette.foreground = HexColor::from_source("#123456");
    context.appearance = Appearance::Light;
    for term in [&mut s, &mut restored] {
        term.update_context(context)?;
        term.write("?\x07\x1b[14t\x1b[16t\x1bP$qm\x1b\\")?;
        term.notify_appearance_may_have_changed()?;
        assert_eq!(
            term.take_responses(),
            [
                "\x1b]10;rgb:1212/3434/5656\x07",
                "\x1b[4;51;72t",
                "\x1b[6;17;9t",
                "\x1bP1$r0m\x1b\\",
                "\x1b[?997;2n"
            ]
        );
        assert_eq!(term.metadata().cwd_hint(), Some("/tmp/soda smoke"));
        term.write("\x1bc")?;
        term.notify_appearance_may_have_changed()?;
        assert_eq!(term.metadata().title(), "before");
        assert!(term.take_responses().is_empty());
        term.reset();
        assert_eq!(term.metadata().title(), "");
        term.write("\x1b]10;?\x07")?;
        assert_eq!(term.take_responses(), ["\x1b]10;rgb:AaAa/BbBb/CcCc\x07"]);
    }
    for width in [WidthProfile::Mirror6, WidthProfile::Replica11] {
        let mut replica = Session::new_with_role(
            Config {
                cols: 12,
                rows: 3,
                scrollback: 8,
                width,
                ..Config::default()
            },
            ResponseRole::Replica,
        )?;
        replica.write("\x1b]2;replica\x07\x1b[?2031h\x1b]10;")?;
        let mut restored = Session::restore(&replica.checkpoint()?)?;
        restored.write(&"?\x07\x1b[6n\x1bP$qm\x1b\\".repeat(2000))?;
        assert!(restored.take_responses().is_empty());
        assert!(!restored.is_poisoned());
        assert_eq!(restored.metadata().title(), "replica");
        restored.reset();
        assert_eq!(restored.response_role(), ResponseRole::Replica);
        restored.write("\x1b[c")?;
        assert!(restored.take_responses().is_empty());
    }
    println!(
        "terminal smoke: 2 width profiles, buffers/history, resize, checkpoint/replay, reset, attributes, reverse wrap, compatible queries/metadata/context notifications, explicit replica reply suppression; finite adoption only"
    );
    Ok(())
}
