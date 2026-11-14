//! Isolated finite engine probe, not the live server/TUI or a formal performance test.
use serde_json::json;
use sodashitsu_terminal::{Config, Session, WidthProfile};
use std::io::{self, BufRead, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 3
        || !["1", "9", "32"].contains(&args[0].as_str())
        || !["6", "11"].contains(&args[1].as_str())
        || !["empty", "history", "rich"].contains(&args[2].as_str())
    {
        return Err("expected panes(1|9|32) profile(6|11) state(empty|history|rich)".into());
    }
    let panes: usize = args[0].parse()?;
    let profile: u8 = args[1].parse()?;
    let state = &args[2];
    let input = match state.as_str() {
        "history" => ("x".repeat(120) + "\r\n").repeat(6000),
        "rich" => "\x1b[38;2;12;34;56m\x1b]8;id=shared;https://example.test/\x1b\\e\u{301}漢字 LINK\x1b[0m\x1b]8;;\x1b\\\r\n".repeat(6000),
        _ => String::new(),
    };
    let mut sessions = Vec::with_capacity(panes);
    for _ in 0..panes {
        let mut session = Session::new(Config {
            width: if profile == 6 {
                WidthProfile::Mirror6
            } else {
                WidthProfile::Replica11
            },
            ..Config::default()
        })?;
        session.write(&input)?;
        sessions.push(session);
    }
    let histories: Vec<_> = sessions
        .iter()
        .map(|session| session.view().normal().history_lines())
        .collect();
    let first = sessions[0].view().normal();
    let first_line: String = (0..132)
        .map(|column| first.cell(first.line_range().start, column).unwrap().text())
        .collect();
    let cursor = first.cursor();
    println!(
        "{}",
        json!({
            "schemaVersion": 1, "implementation": "candidate", "panes": panes,
            "profile": profile, "state": state, "columns": 132, "rows": 43,
            "scrollback": 5000, "histories": histories, "inputBytes": sessions[0].accepted_input_bytes(),
            "firstLine": first_line.trim_end_matches(' '), "cursor": [cursor.0, cursor.1],
            "alternateActive": sessions[0].view().alternate_active(),
        })
    );
    io::stdout().flush()?;
    // Keep both the common input and the finite per-session journals alive throughout sampling.
    if let Some(line) = io::stdin().lock().lines().next()
        && line? != "exit"
    {
        return Err("invalid control".into());
    }
    std::hint::black_box((&sessions, &input));
    Ok(())
}
