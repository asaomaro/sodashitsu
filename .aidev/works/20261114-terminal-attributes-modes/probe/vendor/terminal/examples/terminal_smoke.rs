use sodashitsu_terminal::{Config, Session, WidthProfile};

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
        assert!(!restored.take_native_responses().is_empty());
        assert!(!restored.view().alternate_active());
        restored.reset();
        assert_eq!(restored.dimensions(), (16, 3));
        assert_eq!(restored.view().active().cursor(), (0, 0));
    }
    println!(
        "terminal smoke: 2 width profiles, buffers/history, resize, checkpoint/replay, reset; native diagnostics only"
    );
    Ok(())
}
