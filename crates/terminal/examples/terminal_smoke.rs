use sodashitsu_terminal::{Appearance, CellPixels, Config, QueryContext, ResponseRole, Session};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config {
        cols: 16,
        rows: 3,
        scrollback: 8,
        ..Config::default()
    };
    let mut s = Session::new(config)?;
    s.write("A😀🙂🫠B")?;
    assert_eq!(s.view().active().cursor(), (8, 0));
    s.write("\r\ne\u{301}漢字")?;
    assert_eq!(s.view().active().cursor(), (5, 1));
    s.write("\r\n1\r\n2\r\n3\r\n4\x1b[?1049halt")?;
    assert!(s.view().alternate_active());
    assert!(s.view().normal().history_lines() > 0);
    s.resize(12, 4)?;
    let mut restored = Session::restore(&s.checkpoint()?)?;
    assert_eq!(s.view().projection()?, restored.view().projection()?);
    restored.write("\x1b[?1049l\x1b[5n")?;
    assert_eq!(restored.take_responses(), ["\x1b[0n"]);
    assert!(!restored.view().alternate_active());
    restored.reset();
    assert_eq!(restored.dimensions(), (16, 3));
    assert_eq!(restored.view().active().cursor(), (0, 0));
    let mut replica = Session::new_with_role(config, ResponseRole::Replica)?;
    replica.write(&"\x1b[5n\x1b[6n".repeat(2000))?;
    assert!(replica.take_responses().is_empty());
    assert!(!replica.is_poisoned());
    replica.write("漢字")?;
    let mut restored = Session::restore(&replica.checkpoint()?)?;
    assert_eq!(restored.response_role(), ResponseRole::Replica);
    assert!(restored.take_responses().is_empty());
    assert_eq!(replica.view().projection()?, restored.view().projection()?);
    let context = QueryContext {
        appearance: Some(Appearance::Dark),
        cell_pixels: Some(CellPixels::new(10, 20)?),
        ..QueryContext::default()
    };
    let mut native = Session::new_with_context(config, context)?;
    native.write("\x1b]2;pending\x1b")?;
    assert_eq!(native.metadata().title(), "");
    let mut native = Session::restore(&native.checkpoint()?)?;
    native.write("\\\x1b]9;4;1;25\x07\x1b[14t\x1b[16t\x1b[?996n\x1bP$qm\x1b\\")?;
    assert_eq!(native.metadata().title(), "pending");
    assert_eq!(native.metadata().progress().unwrap().percent(), Some(25));
    assert_eq!(
        native.take_responses(),
        [
            "\x1b[4;60;160t",
            "\x1b[6;20;10t",
            "\x1b[?997;1n",
            "\x1bP1$r0;39;49m\x1b\\"
        ]
    );
    native.write("A\r\nB\x1b[1J")?;
    assert_eq!(native.view().active().cell(0, 0).unwrap().character(), ' ');
    native.reset();
    native.write("\x1b[20hA\nB\x1b[20l\nC")?;
    assert_eq!(native.view().active().cell(1, 0).unwrap().character(), 'B');
    assert_eq!(native.view().active().cell(2, 1).unwrap().character(), 'C');
    println!(
        "native terminal smoke: Unicode, buffers/history, checkpoint/reset, owner/replica, complete strings, typed hints, real metrics/status and erase; finite session only"
    );
    Ok(())
}
