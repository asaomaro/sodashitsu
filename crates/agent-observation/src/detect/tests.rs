use super::*;
use crate::{
    Error,
    test_support::{draw, feed, terminal},
};

const CODEX: [(usize, &str); 2] = [(21, "› "), (22, "? for shortcuts")];
const CLAUDE: [(usize, &str); 4] = [
    (20, "────────────────"),
    (21, "❯ "),
    (22, "────────────────"),
    (23, "? for shortcuts"),
];
fn composer(kind: Kind, above: Option<&str>) -> sodashitsu_terminal::LiveSession {
    let mut t = terminal(100, 24);
    let mut lines = if kind == Kind::Codex {
        CODEX.to_vec()
    } else {
        CLAUDE.to_vec()
    };
    if let Some(line) = above {
        lines.push((if kind == Kind::Codex { 20 } else { 19 }, line));
    }
    draw(&mut t, &lines, (2, 21));
    t
}
fn evidence(kind: Kind, t: &sodashitsu_terminal::LiveSession) -> Evidence {
    detect(kind, &Screen::capture(t).unwrap())
}
#[test]
fn actual_vt_empty_current_composers_with_footer_are_idle_inferences() {
    for kind in [Kind::Codex, Kind::Claude] {
        assert_eq!(evidence(kind, &composer(kind, None)), Evidence::ScreenIdle);
    }
}
#[test]
fn actual_vt_timer_and_interrupt_above_current_composer_are_working() {
    for (kind, busy) in [
        (Kind::Codex, "◦ Working (1m 02s • esc to interrupt)"),
        (Kind::Claude, "✻ Thinking… (2s • esc to interrupt)"),
    ] {
        assert_eq!(
            evidence(kind, &composer(kind, Some(busy))),
            Evidence::ScreenWorking
        );
    }
}
#[test]
fn native_footer_and_busy_gutter_are_supported_without_normalizing_prompt_text() {
    for kind in [Kind::Claude, Kind::Codex] {
        let mut t = composer(kind, None);
        feed(
            &mut t,
            if kind == Kind::Codex {
                "\x1b[23;1H  ? for shortcuts\x1b[22;3H"
            } else {
                "\x1b[24;1H  ? for shortcuts\x1b[22;3H"
            },
        );
        assert_eq!(evidence(kind, &t), Evidence::ScreenIdle);
        feed(
            &mut t,
            if kind == Kind::Codex {
                "\x1b[21;1H  ◦ Working (2s • esc to interrupt)\x1b[22;3H"
            } else {
                "\x1b[20;1H  ✻ Thinking… (2s • esc to interrupt)\x1b[22;3H"
            },
        );
        assert_eq!(evidence(kind, &t), Evidence::ScreenWorking);
        feed(
            &mut t,
            if kind == Kind::Codex {
                "\x1b[22;1H\x1b[2K  › \x1b[22;5H"
            } else {
                "\x1b[22;1H\x1b[2K  ❯ \x1b[22;5H"
            },
        );
        assert_eq!(evidence(kind, &t), Evidence::None);
    }
}
#[test]
fn missing_composer_footer_cursor_mismatch_or_typed_prompt_never_become_idle() {
    for kind in [Kind::Claude, Kind::Codex] {
        let mut t = composer(kind, None);
        feed(&mut t, "typed question");
        assert_eq!(evidence(kind, &t), Evidence::None);
        let mut t = composer(kind, None);
        feed(&mut t, "\x1b[1;1H");
        assert_eq!(evidence(kind, &t), Evidence::None);
        let mut t = composer(kind, None);
        feed(
            &mut t,
            if kind == Kind::Codex {
                "\x1b[23;1H\x1b[2K"
            } else {
                "\x1b[24;1H\x1b[2K"
            },
        );
        feed(&mut t, "\x1b[22;3H");
        assert_eq!(evidence(kind, &t), Evidence::None);
    }
}
#[test]
fn quoted_transcript_auth_errors_and_interruption_do_not_claim_idle() {
    for kind in [Kind::Claude, Kind::Codex] {
        for text in [
            "```console",
            "Showing detailed transcript",
            "↑/↓ to scroll",
            "Sign in to continue",
            "Authentication required",
            "Use /login",
            "Error: quota exceeded",
            "■ Turn interrupted",
            "■ Model interrupted to submit steer instructions.",
        ] {
            assert_eq!(
                evidence(kind, &composer(kind, Some(text))),
                Evidence::None,
                "{kind:?} {text}"
            );
        }
    }
}
#[test]
fn malformed_timer_or_generic_interrupt_text_is_unknown_and_never_idle() {
    for kind in [Kind::Claude, Kind::Codex] {
        for line in [
            "Working",
            "The docs say esc to interrupt",
            "◦ Working (soon • esc to interrupt)",
            "◦ Working (-1s • esc to interrupt)",
            "✻ Thinking… (1h 2s • esc to interrupt)",
        ] {
            let result = evidence(kind, &composer(kind, Some(line)));
            if line == "Working" {
                assert_eq!(result, Evidence::ScreenIdle);
            } else {
                assert_eq!(result, Evidence::None, "{kind:?} {line}");
            }
        }
    }
}
fn blocked(kind: Kind, busy: bool) -> sodashitsu_terminal::LiveSession {
    let mut t = terminal(100, 24);
    let mut lines = if kind == Kind::Codex {
        vec![
            (19, "Would you like to run the following command?"),
            (20, "› 1. Yes, proceed (y)"),
            (21, "  2. No, and tell Codex what to do differently (esc)"),
            (22, "Press enter to confirm or esc to cancel"),
        ]
    } else {
        vec![
            (19, "Do you want to proceed?"),
            (20, "❯ 1. Yes"),
            (21, "  2. No"),
            (22, "Enter to confirm · Esc to cancel"),
        ]
    };
    if busy {
        lines.push((
            18,
            if kind == Kind::Codex {
                "◦ Working (2s • esc to interrupt)"
            } else {
                "✻ Thinking… (2s • esc to interrupt)"
            },
        ));
    }
    draw(&mut t, &lines, (2, 20));
    t
}
#[test]
fn explicit_current_permission_choice_and_confirm_cancel_are_blocked_inferences() {
    for kind in [Kind::Claude, Kind::Codex] {
        assert_eq!(
            evidence(kind, &blocked(kind, false)),
            Evidence::ScreenBlocked
        );
    }
}
#[test]
fn contradictory_busy_permission_or_wrong_cursor_is_unknown() {
    for kind in [Kind::Claude, Kind::Codex] {
        assert_eq!(evidence(kind, &blocked(kind, true)), Evidence::None);
        let mut t = blocked(kind, false);
        feed(&mut t, "\x1b[1;1H");
        assert_eq!(evidence(kind, &t), Evidence::None);
    }
}
#[test]
fn generic_yes_no_prose_and_incomplete_dialogs_are_unknown() {
    let mut t = terminal(100, 24);
    draw(
        &mut t,
        &[
            (20, "Do you want to proceed? Yes no"),
            (21, "esc to cancel"),
        ],
        (2, 20),
    );
    for kind in [Kind::Claude, Kind::Codex] {
        assert_eq!(evidence(kind, &t), Evidence::None);
    }
}
#[test]
fn other_kinds_never_inherit_claude_or_codex_screen_state() {
    let t = composer(Kind::Codex, None);
    for kind in [Kind::Muse, Kind::Agy, Kind::Copilot] {
        assert_eq!(evidence(kind, &t), Evidence::None);
    }
}
#[test]
fn old_screen_history_and_osc_title_do_not_authorize_current_idle() {
    let mut t = composer(Kind::Codex, None);
    feed(&mut t, "\x1b[24;1H\r\n".repeat(30).as_str());
    feed(&mut t, "\x1b[2J\x1b[H\x1b]0;Ready\x07");
    assert_eq!(evidence(Kind::Codex, &t), Evidence::None);
}
#[test]
fn active_alternate_buffer_is_observed_without_replaying_normal_history() {
    let mut t = composer(Kind::Codex, None);
    feed(&mut t, "\x1b[?1049h");
    assert_eq!(evidence(Kind::Codex, &t), Evidence::None);
    feed(&mut t, "\x1b[?1049l");
    assert_eq!(evidence(Kind::Codex, &t), Evidence::ScreenIdle);
}
#[test]
fn sync_update_width_wrap_and_offscreen_cursor_are_unavailable() {
    let mut t = composer(Kind::Codex, None);
    feed(&mut t, "\x1b[?2026h");
    assert!(matches!(Screen::capture(&t), Err(Error::Unavailable)));
    let t = terminal(257, 24);
    assert!(matches!(Screen::capture(&t), Err(Error::Limit)));
    let mut t = terminal(100, 50);
    draw(&mut t, &[(1, "› "), (2, "? for shortcuts")], (2, 1));
    assert!(matches!(Screen::capture(&t), Err(Error::Unavailable)));
    let mut t = composer(Kind::Codex, None);
    feed(&mut t, &format!("\x1b[1;1H{}\x1b[22;3H", "x".repeat(101)));
    assert!(matches!(Screen::capture(&t), Err(Error::Unavailable)));
}
#[test]
fn combining_bytes_are_counted_without_copying_hyperlinks_or_screen_debug() {
    let mut t = terminal(100, 24);
    let cell = format!("a{}", "\u{301}".repeat(63));
    for row in 0..24 {
        feed(&mut t, &format!("\x1b[{};1H{}", row + 1, cell.repeat(50)));
    }
    assert!(matches!(Screen::capture(&t), Err(Error::Limit)));
    let mut t = composer(Kind::Codex, None);
    feed(
        &mut t,
        "\x1b[1;1H\x1b]8;;https://fixture.invalid/private\x07link\x1b]8;;\x07\x1b[22;3H",
    );
    let s = Screen::capture(&t).unwrap();
    assert_eq!(s.lines[0], "link");
    assert!(s.lines.iter().all(|l| !l.contains("fixture.invalid")));
}
