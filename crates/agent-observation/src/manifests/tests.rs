use super::*;

fn lines(input: &[&str]) -> Vec<String> {
    input.iter().map(|line| line.to_string()).collect()
}

#[test]
fn all_fixed_profiles_compile_in_declared_order() {
    for (id, sources, count) in [
        ("bob", BOB, 2),
        ("copilot", COPILOT, 5),
        ("agy", AGY, 10),
        ("muse", MUSE, 8),
        ("grok", GROK, 13),
        ("cursor", CURSOR, 5),
    ] {
        assert_eq!(
            compile(id, sources)
                .unwrap_or_else(|| panic!("cannot load {id}"))
                .len(),
            count,
            "{id}"
        );
    }
}

#[test]
fn fixed_regions_and_rules_show_evidence_for_the_six_kinds() {
    for (kind, lines, title, progress, expected) in [
        (
            Kind::Bob,
            &[
                "⠇ 処理中… (Enter to steer, Tab to queue)",
                "────────────",
                "❯ 何でも作成",
                "────────────",
                "Agent Mode",
            ][..],
            "",
            "",
            Evidence::ScreenWorking,
        ),
        (
            Kind::Bob,
            &["↑↓ (1/3)", "Enterキーを押して確認"],
            "",
            "",
            Evidence::ScreenBlocked,
        ),
        (
            Kind::Copilot,
            &["◎ Working esc edit prompt"],
            "",
            "",
            Evidence::ScreenWorking,
        ),
        (
            Kind::Copilot,
            &[
                "Do you want to run this command?",
                "↑/↓ to navigate · enter to select · esc to cancel",
                "◎ Working esc edit prompt",
            ],
            "",
            "",
            Evidence::ScreenBlocked,
        ),
        (
            Kind::Agy,
            &[
                "Do you trust the contents of this project?",
                "> Yes, I trust this folder",
                "No, exit",
            ],
            "",
            "",
            Evidence::ScreenBlocked,
        ),
        (
            Kind::Agy,
            &["Done. Spinner chars: ⠋⠙⠹", "│ > "],
            "",
            "",
            Evidence::ScreenIdle,
        ),
        (
            Kind::Agy,
            &["Done.", "❯ "],
            "",
            "",
            Evidence::ScreenIdle,
        ),
        (
            Kind::Agy,
            &["Done.", "› "],
            "",
            "",
            Evidence::ScreenIdle,
        ),
        (Kind::Muse, &["❯ "], "", "", Evidence::ScreenIdle),
        (
            Kind::Grok,
            &[],
            "Action Required",
            "4;1;-1",
            Evidence::ScreenBlocked,
        ),
        (Kind::Grok, &[], "", "4;1;-1", Evidence::ScreenWorking),
        (Kind::Grok, &[], "", "4;0;0", Evidence::ScreenIdle),
        (
            Kind::Cursor,
            &["ctrl+c to stop"],
            "",
            "",
            Evidence::ScreenWorking,
        ),
    ] {
        assert_eq!(
            detect(kind, &self::lines(lines), title, progress),
            expected,
            "{kind:?}"
        );
    }
}

#[test]
fn matching_without_visible_evidence_and_old_prompt_rows_stay_unknown() {
    let bob = lines(&[
        "⠇ unrelated old output",
        "another line",
        "────────────",
        "❯ prompt",
        "────────────",
    ]);
    assert_eq!(detect(Kind::Bob, &bob, "", ""), Evidence::None);
    let copilot = lines(&[
        "◎ Working esc edit prompt",
        "",
        "← open sidebar · Interactive",
    ]);
    assert_eq!(detect(Kind::Copilot, &copilot, "", ""), Evidence::None);
    let short = lines(&["only a generic shell"]);
    for engine in [
        Kind::Bob,
        Kind::Copilot,
        Kind::Agy,
        Kind::Muse,
        Kind::Grok,
        Kind::Cursor,
    ] {
        assert_eq!(detect(engine, &short, "", ""), Evidence::None, "{engine:?}");
    }
}

#[test]
fn ties_keep_definition_order_and_explicit_unknown_overrides_lower_priorities() {
    let first = r#"id = 'test'
[[rules]]
id = 'first'
state = 'working'
visible_working = true
priority = 2
region = 'whole_recent'
contains = ['match']
"#;
    let second = r#"id = 'test'
[[rules]]
id = 'second'
state = 'blocked'
visible_blocker = true
priority = 2
region = 'whole_recent'
all = [{ any = [{ contains = ['match'] }, { contains = ['other'] }] }]
not = [{ contains = ['exclude'] }]
"#;
    let skip = r#"id = 'test'
[[rules]]
id = 'skip'
state = 'unknown'
priority = 3
skip_state_update = true
region = 'whole_recent'
line_regex = ['^Match$']
"#;
    let input = lines(&["Match"]);
    let forward = compile("test", &[first, second]).unwrap();
    let reverse = compile("test", &[second, first]).unwrap();
    let overridden = compile("test", &[second, first, skip]).unwrap();
    assert_eq!(evaluate(&forward, &input, "", ""), Evidence::ScreenWorking);
    assert_eq!(evaluate(&reverse, &input, "", ""), Evidence::ScreenBlocked);
    assert_eq!(evaluate(&overridden, &input, "", ""), Evidence::None);
    assert_eq!(
        evaluate(&reverse, &lines(&["MATCH", "exclude"]), "", ""),
        Evidence::ScreenWorking
    );
    assert!(compile("test", &[first, first]).is_none());
    assert!(compile("wrong", &[first]).is_none());
    assert!(compile("test", &[&first.replace("contains", "contain")]).is_none());
    assert!(
        compile(
            "test",
            &[&first.replace("contains = ['match']", "line_regex = ['[']")]
        )
        .is_none()
    );
}

#[test]
fn a_profile_rejects_rules_without_positive_gates_and_conflicting_overlays() {
    let rule = |state, visible, skip, gate| {
        format!(
            "id = 'test'\n[[rules]]\nid = 'r'\nstate = '{state}'\n{visible}\n{skip}\npriority = 1\nregion = 'whole_recent'\n{gate}"
        )
    };
    let forbidden = [
        (
            "only not",
            rule(
                "working",
                "visible_working = true",
                "",
                "not = [{ contains = ['exclude'] }]",
            ),
        ),
        (
            "only not within all",
            rule(
                "working",
                "visible_working = true",
                "",
                "all = [{ not = [{ contains = ['exclude'] }] }]",
            ),
        ),
        (
            "only not within any of not",
            rule(
                "working",
                "visible_working = true",
                "",
                "contains = ['work']\nnot = [{ any = [{ not = [{ contains = ['exclude'] }] }] }]",
            ),
        ),
        (
            "visible overlay",
            rule(
                "unknown",
                "visible_working = true",
                "skip_state_update = true",
                "contains = ['overlay']",
            ),
        ),
        (
            "overlay with state",
            rule(
                "idle",
                "",
                "skip_state_update = true",
                "contains = ['overlay']",
            ),
        ),
    ];
    let accepted: Vec<_> = forbidden
        .iter()
        .filter_map(|(name, profile)| compile("test", &[profile]).is_some().then_some(*name))
        .collect();
    assert_eq!(accepted, Vec::<&str>::new());
    let double_negative = rule(
        "working",
        "visible_working = true",
        "",
        "contains = ['work']\nnot = [{ not = [{ contains = ['marker'] }] }]",
    );
    let compiled = compile("test", &[&double_negative]).unwrap();
    assert_eq!(
        evaluate(&compiled, &lines(&["work plus marker"]), "", ""),
        Evidence::ScreenWorking
    );
    assert_eq!(
        evaluate(&compiled, &lines(&["work alone"]), "", ""),
        Evidence::None
    );
}

#[test]
fn all_added_profiles_compile_and_have_no_implicit_idle() {
    for (kind, id, sources) in [
        (Kind::Pi, "pi", PI),
        (Kind::Gemini, "gemini", GEMINI),
        (Kind::Devin, "devin", DEVIN),
        (Kind::Cline, "cline", CLINE),
        (Kind::Opencode, "opencode", OPENCODE),
        (Kind::Kimi, "kimi", KIMI),
        (Kind::Kiro, "kiro", KIRO),
        (Kind::Droid, "droid", DROID),
        (Kind::Amp, "amp", AMP),
        (Kind::Hermes, "hermes", HERMES),
        (Kind::Kilo, "kilo", KILO),
        (Kind::Qodercli, "qodercli", QODERCLI),
        (Kind::Qwen, "qwen", QWEN),
        (Kind::Letta, "letta", LETTA),
        (Kind::Maki, "maki", MAKI),
    ] {
        assert!(compile(id, sources).is_some(), "{id}");
        assert_eq!(detect(kind, &[], "", ""), Evidence::None, "{id}");
    }
    assert!(Region::parse("bottom_non_empty_lines(30)").is_some());
    assert!(Region::parse("bottom_non_empty_lines(60)").is_some());
    assert!(Region::parse("bottom_non_empty_lines(61)").is_some());
    assert!(Region::parse("bottom_non_empty_lines(0)").is_none());
}

#[test]
fn added_profiles_recognize_explicit_idle_evidence() {
    for (kind, rows, title) in [
        (Kind::Devin, &["❭ Ask Devin to build", "context:"][..], ""),
        (Kind::Cline, &["❯", "─ (Tab) Shift+Tab"][..], ""),
        (
            Kind::Kiro,
            &["> Ask a question or describe a task"][..],
            "",
        ),
        (Kind::Amp, &[][..], " - amp - "),
        (Kind::Hermes, &[][..], "✓ ready"),
        (Kind::Qwen, &["> type your message"][..], ""),
        (Kind::Letta, &["›"][..], ""),
        (Kind::Maki, &[" [BUILD]"][..], ""),
    ] {
        assert_eq!(
            detect(kind, &lines(rows), title, ""),
            Evidence::ScreenIdle,
            "{kind:?}"
        );
    }
}

#[test]
fn herdr_display_engine_compiles_claude_and_codex_and_uses_idle_fallback() {
    assert!(compile("claude", CLAUDE).is_some());
    assert!(compile("codex", CODEX).is_some());

    // DEFAULT_KNOWN_AGENT_IDLE_FALLBACK: no rule matched -> idle (plain, visible_idle = false)
    for kind in [Kind::Claude, Kind::Codex, Kind::Agy] {
        assert_eq!(
            detect_display_manifest(kind, &lines(&["ordinary output"]), "", ""),
            DisplayJudgment::State {
                state: State::Idle,
                visible_idle: false,
                visible_working: false,
                visible_blocker: false,
            },
            "{kind:?}"
        );
    }

    // Codex working via screen fallback & OSC title spinner
    assert_eq!(
        detect_display_manifest(
            Kind::Codex,
            &lines(&["• Working (12s • esc to interrupt)"]),
            "",
            ""
        ),
        DisplayJudgment::State {
            state: State::Working,
            visible_idle: false,
            visible_working: true,
            visible_blocker: false,
        }
    );
    assert_eq!(
        detect_display_manifest(Kind::Codex, &[], "⠋ codex", ""),
        DisplayJudgment::State {
            state: State::Working,
            visible_idle: false,
            visible_working: true,
            visible_blocker: false,
        }
    );
    // Codex OSC title idle
    assert_eq!(
        detect_display_manifest(Kind::Codex, &[], "codex", ""),
        DisplayJudgment::State {
            state: State::Idle,
            visible_idle: true,
            visible_working: false,
            visible_blocker: false,
        }
    );
    // Claude working via OSC title & skip_state_update on transcript viewer
    assert_eq!(
        detect_display_manifest(Kind::Claude, &[], "⠋ claude", ""),
        DisplayJudgment::State {
            state: State::Working,
            visible_idle: false,
            visible_working: true,
            visible_blocker: false,
        }
    );
    assert_eq!(
        detect_display_manifest(
            Kind::Claude,
            &lines(&["Showing detailed transcript", "? for shortcuts"]),
            "",
            ""
        ),
        DisplayJudgment::Skip
    );
}
