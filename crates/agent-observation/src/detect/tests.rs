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
fn permission_lines(kind: Kind) -> [&'static str; 4] {
    if kind == Kind::Codex {
        [
            "Would you like to run the following command?",
            "› 1. Yes, proceed (y)",
            "  2. No, and tell Codex what to do differently (esc)",
            "Press enter to confirm or esc to cancel",
        ]
    } else {
        [
            "Do you want to proceed?",
            "❯ 1. Yes",
            "  2. No",
            "Enter to confirm · Esc to cancel",
        ]
    }
}
fn blocked(kind: Kind, busy: bool) -> sodashitsu_terminal::LiveSession {
    let mut t = terminal(100, 24);
    let mut lines: Vec<_> = (19..).zip(permission_lines(kind)).collect();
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
fn explicit_approval_choice_requires_the_supported_current_selection() {
    for kind in [Kind::Claude, Kind::Codex] {
        let mut decision = blocked(kind, false);
        let screen = Screen::capture_visible(&decision).unwrap();
        assert!(explicit_approval_choice(kind, &screen));
        let contradicted = blocked(kind, true);
        let screen = Screen::capture_visible(&contradicted).unwrap();
        assert!(!explicit_approval_choice(kind, &screen));
        feed(&mut decision, "\x1b[22;3H");
        let screen = Screen::capture_visible(&decision).unwrap();
        assert!(!explicit_approval_choice(kind, &screen));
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
    for kind in [
        Kind::Muse,
        Kind::Copilot,
        Kind::Bob,
        Kind::Grok,
        Kind::Cursor,
    ] {
        assert_eq!(evidence(kind, &t), Evidence::None);
    }
}
#[test]
fn visible_idle_for_an_additional_kind_does_not_make_its_composer_editable() {
    let mut t = terminal(100, 24);
    draw(&mut t, &[(20, "❯ ")], (2, 20));
    let screen = Screen::capture(&t).unwrap();
    assert_eq!(detect(Kind::Muse, &screen), Evidence::ScreenIdle);
    assert!(!editable_composer(Kind::Muse, &screen));
}
#[test]
fn actual_grok_osc_has_private_screen_evidence_with_original_rule_priority() {
    let mut t = terminal(100, 24);
    assert_eq!(evidence(Kind::Grok, &t), Evidence::None);
    feed(
        &mut t,
        &format!("\x1b]2;Action Required{}\x07", "x".repeat(4096)),
    );
    assert_eq!(evidence(Kind::Grok, &t), Evidence::None);
    feed(&mut t, "\x1b[?2026h\x1b]9;4;1;-1\x07");
    assert!(matches!(Screen::capture(&t), Err(Error::Unavailable)));
    feed(&mut t, "\x1b[?2026l");
    assert_eq!(evidence(Kind::Grok, &t), Evidence::ScreenWorking);
    for kind in [Kind::Claude, Kind::Codex, Kind::Cursor] {
        assert_eq!(evidence(kind, &t), Evidence::None);
    }
    feed(&mut t, "\x1b]2;Action Required\x1b\\");
    assert_eq!(evidence(Kind::Grok, &t), Evidence::ScreenBlocked);
    let screen = Screen::capture_visible(&t).unwrap();
    assert!(!explicit_approval_choice(Kind::Grok, &screen));
    feed(&mut t, "\x1b]2;\x07\x1b]9;4;0;0\x07");
    let idle = Screen::capture(&t).unwrap();
    assert_eq!(detect(Kind::Grok, &idle), Evidence::ScreenIdle);
    assert!(!editable_composer(Kind::Grok, &idle));
    feed(&mut t, "\x1b]9;4;1;7\x07");
    assert_eq!(evidence(Kind::Grok, &t), Evidence::None);
    feed(&mut t, "\x1b]9;4;1;-1\x07\x1bc");
    assert_eq!(evidence(Kind::Grok, &t), Evidence::None);
}
#[test]
fn a_title_with_a_dropped_control_is_visible_but_is_not_grok_evidence() {
    let mut t = terminal(100, 24);
    feed(&mut t, "\x1b]0;Action \0Required\x07");
    assert_eq!(t.metadata().title(), "Action Required");
    assert_eq!(evidence(Kind::Grok, &t), Evidence::None);
    feed(&mut t, "\x1b[22t\x1b]2;Action Required\x07");
    assert_eq!(evidence(Kind::Grok, &t), Evidence::ScreenBlocked);
    feed(&mut t, "\x1b[23t");
    assert_eq!(t.metadata().title(), "Action Required");
    assert_eq!(evidence(Kind::Grok, &t), Evidence::None);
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
fn bounded_foreground_rules_work_with_a_high_cursor_and_physical_wrapping() {
    let mut t = terminal(80, 40);
    feed(&mut t, "\x1b[1;1H\x1b]9;4;1;-1\x07");
    let above = Screen::capture_observation(&t).unwrap();
    assert_eq!(above.lines.len(), 24);
    assert_eq!(detect(Kind::Grok, &above), Evidence::ScreenWorking);
    assert!(matches!(Screen::capture(&t), Err(Error::Unavailable)));

    feed(
        &mut t,
        &format!(
            "\x1b[24;1H{}\x1b[39;1H›\x1b[40;1H? for shortcuts\x1b[39;3H",
            "x".repeat(81)
        ),
    );
    let wrapped = Screen::capture_observation(&t).unwrap();
    assert!(!wrapped.composer_geometry);
    assert_eq!(detect(Kind::Grok, &wrapped), Evidence::ScreenWorking);
    assert_eq!(detect(Kind::Codex, &wrapped), Evidence::ScreenIdle);
    assert!(!editable_composer(Kind::Codex, &wrapped));
    assert!(matches!(
        Screen::capture_visible(&t),
        Err(Error::Unavailable)
    ));

    // Codex working with wrapped output, code block, and bullet-less busy line.
    let mut codex_busy = terminal(80, 40);
    feed(
        &mut codex_busy,
        &format!(
            "\x1b[20;1H```rust\r\nerror: sample\r\n{}\x1b[37;1HWorking (12s • esc to interrupt)\x1b[39;1H›\x1b[40;1Hgpt-5.4 · 95% left · ~/project\x1b[39;3H",
            "x".repeat(81)
        ),
    );
    let busy_screen = Screen::capture_observation(&codex_busy).unwrap();
    assert!(!busy_screen.composer_geometry);
    assert_eq!(detect(Kind::Codex, &busy_screen), Evidence::ScreenWorking);

    // Codex OSC title Braille spinner.
    let mut codex_osc = terminal(80, 24);
    feed(&mut codex_osc, "\x1b]0;⠋ codex\x07");
    let osc_screen = Screen::capture_observation(&codex_osc).unwrap();
    assert_eq!(detect(Kind::Codex, &osc_screen), Evidence::ScreenWorking);

    // Codex single-line modern footer (including Windows path and narrow % left).
    let mut codex_win = terminal(100, 24);
    draw(
        &mut codex_win,
        &[(21, "›"), (22, "gpt-5.4 · 92% left · C:\\Users\\dev\\repo")],
        (2, 21),
    );
    let win_screen = Screen::capture_observation(&codex_win).unwrap();
    assert_eq!(detect(Kind::Codex, &win_screen), Evidence::ScreenIdle);

    let mut codex_narrow = terminal(80, 24);
    draw(&mut codex_narrow, &[(21, "›"), (22, "gpt-5.4 · 95% left")], (2, 21));
    let narrow_screen = Screen::capture_observation(&codex_narrow).unwrap();
    assert_eq!(detect(Kind::Codex, &narrow_screen), Evidence::ScreenIdle);

    // Codex idle after handoff replay (cursor parked on footer line instead of prompt col 2).
    let mut codex_handoff = terminal(80, 24);
    feed(&mut codex_handoff, "Done.\r\n›\r\ngpt-5.4 · 95% left · ~/project");
    let handoff_screen = Screen::capture_observation(&codex_handoff).unwrap();
    assert_eq!(detect(Kind::Codex, &handoff_screen), Evidence::ScreenIdle);

    // Claude idle with wrapped output above composer and accept-edits footer.
    let mut claude_wrapped = terminal(80, 24);
    feed(
        &mut claude_wrapped,
        &format!(
            "\x1b[1;1H{}\x1b[21;1H──────────\x1b[22;1H❯ \x1b[23;1H──────────\x1b[24;1H⏵⏵ accept edits on (shift+tab to cycle)\x1b[22;3H",
            "x".repeat(81)
        ),
    );
    let claude_screen = Screen::capture_observation(&claude_wrapped).unwrap();
    assert!(!claude_screen.composer_geometry);
    assert_eq!(detect(Kind::Claude, &claude_screen), Evidence::ScreenIdle);
    assert!(!editable_composer(Kind::Claude, &claude_screen));

    feed(&mut t, "\x1b[40;1H\x1b[2K◎ Working esc edit prompt");
    let wrapped = Screen::capture_observation(&t).unwrap();
    assert_eq!(detect(Kind::Copilot, &wrapped), Evidence::ScreenWorking);
    feed(&mut t, "\x1b[?2026h");
    assert!(matches!(
        Screen::capture_observation(&t),
        Err(Error::Unavailable)
    ));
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

fn current_composer(kind: Kind) -> sodashitsu_terminal::LiveSession {
    if kind == Kind::Claude {
        let mut t = composer(kind, None);
        feed(
            &mut t,
            "\x1b[22;1H❯\u{a0}\x1b[24;1H\x1b[2K⏵⏵ auto mode on (shift+tab to cycle) · ← for agents\x1b[22;3H",
        );
        return t;
    }
    let mut t = terminal(120, 27);
    draw(
        &mut t,
        &[
            (21, "› \x1b[2mAsk Codex to do anything\x1b[0m"),
            (23, "  gpt-5 default · /tmp/private"),
            (
                24,
                "  ? for shortcuts                           ⚠ 1 warning · f2 to view",
            ),
        ],
        (2, 21),
    );
    t
}

#[test]
fn current_codex_composer_requires_dimmed_placeholder_and_native_footer() {
    let mut t = current_composer(Kind::Codex);
    assert_eq!(evidence(Kind::Codex, &t), Evidence::ScreenIdle);
    feed(&mut t, "\x1b[25;1H\x1b[2K  ? for shortcuts\x1b[22;3H");
    assert_eq!(evidence(Kind::Codex, &t), Evidence::ScreenIdle);
    feed(
        &mut t,
        "\x1b[25;1H\x1b[2K  ? for shortcuts  ⚠ permit · f2 to view\x1b[22;3H",
    );
    assert_eq!(evidence(Kind::Codex, &t), Evidence::None);
    feed(&mut t, "\x1b[25;1H\x1b[2K  ? for shortcuts\x1b[22;3H");
    feed(&mut t, "\x1b[22;3HAsk Codex to do anything\x1b[22;3H");
    assert_eq!(evidence(Kind::Codex, &t), Evidence::None);
}

#[test]
fn codex_agent_navigation_footer_keeps_empty_composer_guards() {
    let mut terminal = current_composer(Kind::Codex);
    feed(
        &mut terminal,
        "\x1b[25;1H\x1b[2K  ← for agents · ? for shortcuts\x1b[22;3H",
    );
    let screen = Screen::capture(&terminal).unwrap();
    assert_eq!(detect(Kind::Codex, &screen), Evidence::ScreenIdle);
    assert!(editable_composer(Kind::Codex, &screen));
    feed(
        &mut terminal,
        "\x1b[25;1H\x1b[2K  ← for agent · ? for shortcuts\x1b[22;3H",
    );
    assert_eq!(evidence(Kind::Codex, &terminal), Evidence::None);
    feed(
        &mut terminal,
        "\x1b[25;1H\x1b[2K  ← for agents · ? for shortcuts\x1b[22;3Htyped\x1b[22;3H",
    );
    assert_eq!(evidence(Kind::Codex, &terminal), Evidence::None);
}

#[test]
fn codex_wrapped_multiword_model_footer_and_compact_agent_nav_are_detected() {
    let mut t = terminal(90, 26);
    draw(
        &mut t,
        &[
            (20, "› \x1b[2mAsk Codex to do anything\x1b[0m"),
            (
                22,
                "GPT-6.3 Astra medium · Ask for approval · yukkuri-work · main · +221 -0 · weekly 64%",
            ),
            (
                23,
                "left · Context 79% left · 270M in · 751K out · Main [default]",
            ),
            (
                24,
                "←for agents · ? for shortcuts                  ⚠ 1 warning · f2 to view",
            ),
        ],
        (2, 20),
    );
    assert_eq!(evidence(Kind::Codex, &t), Evidence::ScreenIdle);
}

#[test]
fn current_claude_auto_mode_requires_its_empty_prompt_and_footer_together() {
    let mut t = current_composer(Kind::Claude);
    assert_eq!(evidence(Kind::Claude, &t), Evidence::ScreenIdle);
    feed(&mut t, "typed\x1b[22;3H");
    assert_eq!(evidence(Kind::Claude, &t), Evidence::None);

    let mut t = current_composer(Kind::Claude);
    feed(&mut t, "\x1b[22;2H \x1b[22;3H");
    assert_eq!(evidence(Kind::Claude, &t), Evidence::None);
    let mut t = current_composer(Kind::Claude);
    feed(&mut t, "\x1b[24;1H\x1b[2K? for shortcuts\x1b[22;3H");
    assert_eq!(evidence(Kind::Claude, &t), Evidence::None);
}

#[test]
fn claude_composer_without_agent_navigation_requires_its_exact_footer_and_empty_input() {
    let mut terminal = current_composer(Kind::Claude);
    feed(
        &mut terminal,
        "\x1b[24;1H\x1b[2K⏵⏵ auto mode on (shift+tab to cycle)\x1b[22;3H",
    );
    assert_eq!(evidence(Kind::Claude, &terminal), Evidence::ScreenIdle);

    feed(&mut terminal, "draft\x1b[22;3H");
    assert_eq!(evidence(Kind::Claude, &terminal), Evidence::None);
    feed(
        &mut terminal,
        "\x1b[22;1H\x1b[2K❯\u{a0}\x1b[24;1H\x1b[2K⏵⏵ auto mode on (shift+tab to cycle) · other\x1b[22;3H",
    );
    assert_eq!(evidence(Kind::Claude, &terminal), Evidence::None);
}

#[test]
fn current_composers_do_not_mask_authentication_permission_or_working() {
    let overlay = |terminal: &mut sodashitsu_terminal::LiveSession, row, text| {
        feed(terminal, &format!("\x1b[{};1H{text}\x1b[22;3H", row + 1));
    };
    for (kind, row, working) in [
        (Kind::Codex, 20, "◦ Working (2s • esc to interrupt)"),
        (Kind::Claude, 19, "✻ Thinking… (2s • esc to interrupt)"),
    ] {
        let mut t = current_composer(kind);
        overlay(&mut t, row, "Sign in to continue");
        assert_eq!(evidence(kind, &t), Evidence::None);

        let mut t = current_composer(kind);
        for (row, line) in (12..).zip(permission_lines(kind)) {
            overlay(&mut t, row, line);
        }
        assert_eq!(evidence(kind, &t), Evidence::None);

        let mut t = current_composer(kind);
        overlay(&mut t, row, working);
        assert_eq!(evidence(kind, &t), Evidence::ScreenWorking);
    }
}

#[test]
fn continued_input_requires_a_current_composer_instead_of_an_unrecognized_dialog() {
    for (kind, lines) in [
        (
            Kind::Codex,
            vec![
                (19, "› Scheduled line 1"),
                (20, "  line 2 and more Unicode 確認"),
                (23, "  gpt-5 default · /tmp/private"),
                (24, "                        ⚠ 1 warning · f2 to view"),
            ],
        ),
        (
            Kind::Claude,
            vec![
                (18, "────────────────"),
                (19, "❯\u{a0}Scheduled line 1"),
                (20, "  line 2 and more Unicode 確認"),
                (21, "────────────────"),
                (22, "  ⏵⏵ auto mode on (shift+tab to cycle)"),
            ],
        ),
    ] {
        let mut term = terminal(120, 27);
        draw(&mut term, &lines, (30, 20));
        let screen = Screen::capture(&term).unwrap();
        assert!(editable_composer(kind, &screen), "{kind:?}");
        assert_ne!(detect(kind, &screen), Evidence::ScreenIdle);
        for conflicting in [
            "Would you like to run the following command?",
            "Do you want to proceed?",
            "Sign in to continue",
            "◦ Working (1m 02s • esc to interrupt)",
        ] {
            let mut conflicting_lines = lines.clone();
            conflicting_lines.push((16, conflicting));
            draw(&mut term, &conflicting_lines, (30, 20));
            assert!(
                !editable_composer(kind, &Screen::capture(&term).unwrap()),
                "{kind:?} accepted a stale composer under {conflicting}"
            );
        }
        draw(&mut term, &lines, (30, 20));
        feed(
            &mut term,
            "\x1b[22;1H\x1b[2KPress enter to confirm or esc to cancel\x1b[21;3H",
        );
        assert!(!editable_composer(kind, &Screen::capture(&term).unwrap()));
    }
}

#[test]
fn tracked_composer_recheck_reads_above_the_observation_crop() {
    let mut term = terminal(132, 43);
    draw(
        &mut term,
        &[
            (15, "Would you like to run the following command?"),
            (39, "› scheduled text"),
            (40, "? for shortcuts"),
        ],
        (15, 39),
    );
    assert!(editable_composer(
        Kind::Codex,
        &Screen::capture(&term).unwrap()
    ));
    assert!(!editable_composer(
        Kind::Codex,
        &Screen::capture_visible(&term).unwrap()
    ));
}

#[test]
fn qwen_observes_six_prior_rows_without_changing_normal_capture() {
    let mut t = terminal(80, 40);
    feed(&mut t, "\x1b[11;1H> type your message\x1b[40;1H");
    let screen = Screen::capture_observation(&t).unwrap();
    assert_eq!(screen.lines.len(), 24);
    assert_eq!(screen.prior_lines.len(), 6);
    assert_eq!(detect(Kind::Qwen, &screen), Evidence::ScreenIdle);
    assert_eq!(detect(Kind::Pi, &screen), Evidence::None);
    let normal = Screen::capture(&t).unwrap();
    assert_eq!(normal.lines.len(), 24);
    assert!(normal.prior_lines.is_empty());
    let visible = Screen::capture_visible(&t).unwrap();
    assert_eq!(visible.lines.len(), 40);
    assert!(visible.prior_lines.is_empty());
    let wide = terminal(256, 40);
    assert!(Screen::capture_observation(&wide).is_ok());
}

#[test]
fn qwen_extra_budget_failure_preserves_normal_view_without_proving_idle() {
    let mut t = terminal(80, 40);
    let cell = format!("a{}", "\u{301}".repeat(63));
    for row in 11..=15 {
        feed(&mut t, &format!("\x1b[{row};1H{}", cell.repeat(79)));
    }
    feed(&mut t, "\x1b[39;1H> type your message\x1b[40;1H");
    let normal = Screen::capture(&t).unwrap();
    let observed = Screen::capture_observation(&t).unwrap();
    assert_eq!(observed.lines, normal.lines);
    assert_eq!(observed.cursor, normal.cursor);
    assert_eq!(observed.composer_geometry, normal.composer_geometry);
    assert!(observed.prior_lines.is_empty());
    assert!(!observed.extended_available);
    assert_eq!(detect(Kind::Qwen, &observed), Evidence::None);
    feed(&mut t, "\x1b]0;◐ working\x07");
    let with_title = Screen::capture_observation(&t).unwrap();
    assert!(!with_title.extended_available);
    assert_eq!(detect(Kind::Qwen, &with_title), Evidence::ScreenWorking);
}

#[test]
fn qwen_short_terminal_has_complete_extended_region() {
    let mut t = terminal(80, 20);
    feed(&mut t, "\x1b[19;1H> type your message\x1b[20;1H");
    let screen = Screen::capture_observation(&t).unwrap();
    assert!(screen.extended_available);
    assert!(screen.prior_lines.is_empty());
    assert_eq!(detect(Kind::Qwen, &screen), Evidence::ScreenIdle);
}

#[test]
fn blank_visible_rows_are_not_cline_working_evidence() {
    let t = terminal(80, 24);
    let screen = Screen::capture_observation(&t).unwrap();
    assert_eq!(detect(Kind::Cline, &screen), Evidence::None);
}

#[test]
fn muse_fork_composer_requires_the_real_bounded_readonly_or_review_frame() {
    for permission in ["Read only", "Auto-review"] {
        let mut t = terminal(100, 24);
        let status = format!("echo · ~/project · {permission}");
        draw(
            &mut t,
            &[
                (20, "────────────────"),
                (21, "❯ "),
                (22, "────────────────"),
                (23, &status),
            ],
            (2, 21),
        );
        let screen = Screen::capture_visible(&t).unwrap();
        assert!(muse_fork_composer(&screen, false));
        assert!(!editable_composer(Kind::Muse, &screen));
    }
}

#[test]
fn muse_fork_composer_rejects_typed_busy_blocked_and_incomplete_frames() {
    fn frame<'a>(
        extra: &[(usize, &'a str)],
        prompt: &'a str,
        footer_line: &'a str,
        cursor: (usize, usize),
    ) -> sodashitsu_terminal::LiveSession {
        let mut t = terminal(100, 24);
        let mut lines = vec![
            (20, "────────────────"),
            (21, prompt),
            (22, "────────────────"),
            (23, footer_line),
        ];
        lines.extend_from_slice(extra);
        draw(&mut t, &lines, cursor);
        t
    }
    let footer = "echo · ~/project · Read only";
    for t in [
        frame(&[], "❯ user text", footer, (11, 21)),
        frame(
            &[(19, "◆ Working (1s · esc to interrupt)")],
            "❯ ",
            footer,
            (2, 21),
        ),
        frame(
            &[
                (18, "Do you trust this workspace?"),
                (19, "Trust and continue"),
            ],
            "❯ ",
            footer,
            (2, 21),
        ),
        frame(
            &[(19, "Enter to select · Tab for an optional note")],
            "❯ ",
            footer,
            (2, 21),
        ),
        frame(&[], "❯ ", "echo · ~/project · Full access", (2, 21)),
        frame(&[], "❯ ", footer, (1, 21)),
    ] {
        assert!(!muse_fork_composer(
            &Screen::capture_visible(&t).unwrap(),
            false
        ));
    }
    let mut missing_rule = terminal(100, 24);
    draw(
        &mut missing_rule,
        &[(20, "────────────────"), (21, "❯ "), (23, footer)],
        (2, 21),
    );
    assert!(!muse_fork_composer(
        &Screen::capture_visible(&missing_rule).unwrap(),
        false
    ));
}

#[test]
fn muse_notice_split_write_can_keep_only_its_own_filled_frame() {
    let mut t = terminal(100, 24);
    draw(
        &mut t,
        &[
            (20, "────────────────"),
            (21, "❯ notice"),
            (22, "────────────────"),
            (23, "echo · ~/project · Read only"),
        ],
        (8, 21),
    );
    let screen = Screen::capture_visible(&t).unwrap();
    assert!(!muse_fork_composer(&screen, false));
    assert!(muse_fork_composer(&screen, true));
    assert!(!editable_composer(Kind::Muse, &screen));
}

#[test]
fn muse_fork_composer_rejects_trust_above_the_bottom_detection_region() {
    for option in ["Trust and continue", "Use Up/Down"] {
        let mut t = terminal(100, 48);
        let mut lines = vec![
            (2, "Do you trust this workspace?"),
            (3, option),
            (44, "────────────────"),
            (45, "❯ "),
            (46, "────────────────"),
            (47, "echo · ~/project · Read only"),
        ];
        for row in 12..28 {
            lines.push((row, "Fixture output"));
        }
        draw(&mut t, &lines, (2, 45));
        let screen = Screen::capture_visible(&t).unwrap();
        assert_eq!(detect(Kind::Muse, &screen), Evidence::ScreenIdle);
        assert!(!muse_fork_composer(&screen, false));
        assert!(!muse_fork_composer(&screen, true));
    }
}

#[test]
fn muse_current_composer_above_blank_viewport_tail_is_observed() {
    // Actual Muse 1.4.25 browser frame: 56 columns, 44 rows. Its composer is
    // above 27 trailing blank rows; the TS monitor supplies bottomLines(60).
    let mut t = terminal(56, 44);
    draw(
        &mut t,
        &[
            (
                13,
                "────────────────────────────────────────────────────────",
            ),
            (14, "❯ "),
            (
                15,
                "────────────────────────────────────────────────────────",
            ),
            (16, "  echo · ~/project · Read only"),
        ],
        (2, 14),
    );
    let observed = Screen::capture_observation(&t).unwrap();
    assert_eq!(detect(Kind::Muse, &observed), Evidence::ScreenIdle);
}

#[test]
fn muse_extended_window_keeps_visible_working_blocked_and_empty_distinct() {
    let mut working = terminal(80, 44);
    draw(
        &mut working,
        &[
            (13, "◆ Working (1s · esc to interrupt)"),
            (14, "❯ "),
            (16, "echo · ~/project · Read only"),
        ],
        (2, 14),
    );
    assert_eq!(
        detect(Kind::Muse, &Screen::capture_observation(&working).unwrap()),
        Evidence::ScreenWorking
    );
    let mut blocked = terminal(80, 44);
    draw(
        &mut blocked,
        &[
            (12, "Do you trust this workspace?"),
            (13, "Trust and continue"),
            (14, "❯ "),
            (16, "echo · ~/project · Read only"),
        ],
        (2, 14),
    );
    assert_eq!(
        detect(Kind::Muse, &Screen::capture_observation(&blocked).unwrap()),
        Evidence::ScreenBlocked
    );
    assert_eq!(
        detect(
            Kind::Muse,
            &Screen::capture_observation(&terminal(80, 44)).unwrap()
        ),
        Evidence::None
    );
}

#[test]
fn muse_window_is_exactly_sixty_visible_physical_rows_without_history() {
    let mut inside = terminal(80, 80);
    draw(&mut inside, &[(20, "❯ ")], (2, 20));
    assert_eq!(
        detect(Kind::Muse, &Screen::capture_observation(&inside).unwrap()),
        Evidence::ScreenIdle
    );
    let mut outside = terminal(80, 80);
    draw(&mut outside, &[(19, "❯ ")], (2, 19));
    assert_eq!(
        detect(Kind::Muse, &Screen::capture_observation(&outside).unwrap()),
        Evidence::None
    );
    feed(&mut inside, &"\x1b[80;1H\r\n".repeat(80));
    feed(&mut inside, "\x1b[2J\x1b[H");
    assert_eq!(
        detect(Kind::Muse, &Screen::capture_observation(&inside).unwrap()),
        Evidence::None
    );
}

#[test]
fn muse_prefix_budget_failure_keeps_qwen_and_strict_capture_contracts() {
    let mut wide = terminal(256, 40);
    draw(
        &mut wide,
        &[(10, "> type your message"), (25, "❯ ")],
        (2, 25),
    );
    let observed = Screen::capture_observation(&wide).unwrap();
    assert!(observed.extended_available);
    assert_eq!(detect(Kind::Qwen, &observed), Evidence::ScreenIdle);
    assert_eq!(detect(Kind::Muse, &observed), Evidence::None);
    assert_eq!(
        detect(Kind::Muse, &Screen::capture(&wide).unwrap()),
        Evidence::ScreenIdle
    );
    assert!(matches!(Screen::capture_visible(&wide), Err(Error::Limit)));

    let mut heavy = terminal(80, 40);
    let cell = format!("a{}", "\u{301}".repeat(63));
    for row in 1..=5 {
        feed(&mut heavy, &format!("\x1b[{row};1H{}", cell.repeat(79)));
    }
    feed(
        &mut heavy,
        "\x1b[11;1H> type your message\x1b[26;1H❯ \x1b[26;3H",
    );
    let observed = Screen::capture_observation(&heavy).unwrap();
    assert!(observed.extended_available);
    assert_eq!(detect(Kind::Qwen, &observed), Evidence::ScreenIdle);
    assert_eq!(detect(Kind::Muse, &observed), Evidence::None);
}

#[test]
fn muse_notice_accepts_resolved_trust_heading_with_current_empty_composer() {
    // Actual new-worktree terminal after the user's trust answer: the old
    // question heading remains visible above the live Read only composer.
    let mut t = terminal(100, 48);
    draw(
        &mut t,
        &[
            (2, "Do you trust this workspace?"),
            (44, "────────────────"),
            (45, "❯ "),
            (46, "────────────────"),
            (47, "echo · ~/worktrees/fixture · Read only"),
        ],
        (2, 45),
    );
    let screen = Screen::capture_visible(&t).unwrap();
    assert_eq!(detect(Kind::Muse, &screen), Evidence::ScreenIdle);
    assert!(muse_fork_composer(&screen, false));
    assert!(!editable_composer(Kind::Muse, &screen));
}

#[test]
fn muse_notice_multiline_body_keeps_only_its_owned_filled_frame() {
    // Actual first-notice echo: prompt + three continuation lines + rule/footer.
    // The prompt has left the manifest's bottom-five nonempty-line window.
    let mut t = terminal(114, 44);
    draw(
        &mut t,
        &[
            (16, "────────────────"),
            (17, "❯ このセッションは、fork されました。"),
            (18, "  作業フォルダは `/private/worktree` です。"),
            (19, "  元のフォルダのファイルは、変更しないでください。"),
            (20, "  作業フォルダの同じ場所のファイルを使ってください。"),
            (21, "────────────────"),
            (22, "echo · ~/worktrees/fixture · Read only"),
        ],
        (38, 20),
    );
    let screen = Screen::capture_visible(&t).unwrap();
    assert_eq!(detect(Kind::Muse, &screen), Evidence::None);
    assert!(!muse_fork_composer(&screen, false));
    assert!(muse_fork_composer(&screen, true));
    assert!(!editable_composer(Kind::Muse, &screen));
}

#[test]
fn muse_notice_multiline_none_still_rejects_blockers_and_active_progress() {
    for mode in ["interrupt", "trust", "active"] {
        let mut t = terminal(114, 44);
        let mut lines = vec![
            (16, "────────────────"),
            (17, "❯ このセッションは、fork されました。"),
            (18, "  作業フォルダは `/private/worktree` です。"),
            (19, "  元のフォルダのファイルは、変更しないでください。"),
            (20, "  作業フォルダの同じ場所のファイルを使ってください。"),
            (21, "────────────────"),
            (22, "echo · ~/worktrees/fixture · Read only"),
        ];
        lines.extend((2..16).map(|row| (row, "visible output")));
        match mode {
            "interrupt" => lines.push((0, "◆ Working · esc to interrupt")),
            "trust" => {
                lines.push((0, "Do you trust this workspace?"));
                lines.push((1, "Use Up/Down"));
            }
            _ => {}
        }
        draw(&mut t, &lines, (38, 20));
        if mode == "active" {
            feed(&mut t, "\x1b]9;4;1;-1\x07");
        }
        let screen = Screen::capture_visible(&t).unwrap();
        assert_eq!(detect(Kind::Muse, &screen), Evidence::None, "{mode}");
        assert!(!muse_fork_composer(&screen, false), "{mode}");
        assert!(!muse_fork_composer(&screen, true), "{mode}");
        assert!(!editable_composer(Kind::Muse, &screen));
    }
}

fn copilot_fork_frame(
    cols: usize,
    rows: usize,
    footer_line: &str,
    filled: bool,
) -> sodashitsu_terminal::LiveSession {
    let mut t = terminal(cols, rows);
    let top = rows - if filled { 5 } else { 4 };
    let prompt = if filled { "❯ body" } else { "❯ " };
    let mut lines = vec![
        (top, "────────────────"),
        (top + 1, prompt),
        (rows - 2, "────────────────"),
        (rows - 1, footer_line),
    ];
    if filled {
        lines.push((top + 2, "  continuation"));
    }
    let cursor = if filled { (8, top + 2) } else { (2, top + 1) };
    draw(&mut t, &lines, cursor);
    t
}

#[test]
fn copilot_fork_frame_accepts_real_wide_narrow_and_plain_model_captions() {
    for (cols, rows, footer_line, filled) in [
        (
            120,
            40,
            "← open sidebar · Interactive · Manual Approval · / commands · ? help · tab next tab   gpt-5.4 · Medium",
            false,
        ),
        (
            56,
            44,
            "Interactive · Manual Approval · / com gpt-5.4 · Medium",
            false,
        ),
        (
            56,
            44,
            "Interactive · Manual Approval · / commands     gpt-4.1",
            false,
        ),
        (
            56,
            44,
            "Interactive · Manual Approval · @ fil gpt-5.4 · Medium",
            true,
        ),
        (
            56,
            44,
            "Interactive · Manual Approval · @ files · # is gpt-4.1",
            true,
        ),
    ] {
        let t = copilot_fork_frame(cols, rows, footer_line, filled);
        let screen = Screen::capture_visible(&t).unwrap();
        assert!(copilot_fork_composer(&screen, filled), "{footer_line}");
        assert!(!editable_composer(Kind::Copilot, &screen));
        if filled {
            assert!(!copilot_fork_composer(&screen, false));
        }
    }
}

#[test]
fn copilot_fork_frame_rejects_missing_caption_and_unknown_right_side() {
    for (text, filled) in [
        ("Interactive · Manual Approval · / commands", false),
        ("Interactive · Manual Approval · / commands · ? hel", false),
        ("Interactive · Manual Approval · @ files", true),
        ("Interactive · Manual Approval · @ files · # is", true),
        (
            "Interactive · Manual Approval · / commands gpt-5.4 · Ultra",
            false,
        ),
        (
            "Interactive · Manual Approval · / commands gpt-5.4 agent · Medium",
            false,
        ),
        (
            "Interactive · Manual Approval · / commands · ? help bogus tier",
            false,
        ),
    ] {
        let t = copilot_fork_frame(120, 40, text, filled);
        assert!(
            !copilot_fork_composer(&Screen::capture_visible(&t).unwrap(), filled),
            "{text}"
        );
    }
}

#[test]
fn copilot_fork_frame_rejects_active_blocked_and_wrong_cursor() {
    let footer_line = "Interactive · Manual Approval · / commands gpt-4.1";
    for mode in ["working", "blocker", "active", "cursor"] {
        let mut t = copilot_fork_frame(120, 40, footer_line, false);
        match mode {
            "working" => feed(&mut t, "\x1b[2;1H◎ Working · esc interrupt\x1b[38;3H"),
            "blocker" => feed(&mut t, "\x1b[2;1HEnter to select · Esc to cancel\x1b[38;3H"),
            "active" => feed(&mut t, "\x1b]9;4;1;-1\x07"),
            _ => feed(&mut t, "\x1b[38;2H"),
        }
        let screen = Screen::capture_visible(&t).unwrap();
        assert!(!copilot_fork_composer(&screen, false), "{mode}");
    }
}

#[test]
fn copilot_fork_footer_never_promotes_a_truncated_hint_to_a_model() {
    for (full, filled) in [
        (
            "Interactive · Manual Approval · / commands · ? help · tab next tab",
            false,
        ),
        (
            "← open sidebar · Interactive · Manual Approval · / commands · tab next tab",
            false,
        ),
        ("Interactive · Manual Approval · @ files · # issues", true),
    ] {
        for (end, _) in full
            .char_indices()
            .chain(std::iter::once((full.len(), '\0')))
        {
            assert!(
                !copilot_fork_footer(&full[..end], filled),
                "{:?}",
                &full[..end]
            );
        }
    }
    assert!(copilot_fork_footer(
        "Interactive · Manual Approval · / com Auto → gpt-5.4",
        false
    ));
    assert!(!copilot_fork_footer(
        "Interactive · Manual Approval · / com gpt-5.4 · Unknown",
        false
    ));
}
