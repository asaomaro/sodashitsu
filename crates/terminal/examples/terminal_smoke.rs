use sodashitsu_terminal::{Config, ResponseRole, Session};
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
    println!(
        "native terminal smoke: Unicode width/combining/wide, buffers/history, resize/checkpoint/reset, owner/replica replies; finite session only"
    );
    Ok(())
}
