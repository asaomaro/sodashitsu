//! Additional agents use the fixed Herdr rules and Sodashitsu's additions.
//! Region and gate semantics adapt ManifestEngine.ts and Herdr's src/detect/manifest.rs
//! at da6bcd5969779bfe0396bcf89a8025d4375d611e (Apache-2.0, see third_party/herdr).
use crate::{Evidence, Kind, State};
use regex::Regex;
use serde::Deserialize;
use std::{borrow::Cow, collections::BTreeSet, sync::OnceLock};

const CLAUDE: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/claude.toml"
)];
const CODEX: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/codex.toml"
)];
const PI: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/pi.toml"
)];
const GEMINI: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/gemini.toml"
)];
const DEVIN: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/devin.toml"
)];
const CLINE: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/cline.toml"
)];
const OPENCODE: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/opencode.toml"
)];
const KIMI: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/kimi.toml"
)];
const KIRO: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/kiro.toml"
)];
const DROID: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/droid.toml"
)];
const AMP: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/amp.toml"
)];
const HERMES: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/hermes.toml"
)];
const KILO: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/kilo.toml"
)];
const QODERCLI: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/qodercli.toml"
)];
const QWEN: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/qwen.toml"
)];
const LETTA: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/letta.toml"
)];
const MAKI: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/maki.toml"
)];
const BOB: &[&str] = &[include_str!("../assets/agent-detection/bob.toml")];
const COPILOT: &[&str] = &[
    include_str!("../../../third_party/herdr/agent-detection/github-copilot.toml"),
    include_str!("../assets/agent-detection/github-copilot-extra.toml"),
];
const AGY: &[&str] = &[
    include_str!("../../../third_party/herdr/agent-detection/antigravity.toml"),
    include_str!("../assets/agent-detection/antigravity-extra.toml"),
];
const MUSE: &[&str] = &[
    include_str!("../../../third_party/herdr/agent-detection/muse.toml"),
    include_str!("../assets/agent-detection/muse-extra.toml"),
];
const GROK: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/grok.toml"
)];
const CURSOR: &[&str] = &[include_str!(
    "../../../third_party/herdr/agent-detection/cursor.toml"
)];

#[cfg(test)]
fn detect(kind: Kind, lines: &[String], title: &str, progress: &str) -> Evidence {
    detect_extended(kind, lines, title, progress, true)
}
/// Canonical herdr display-state evaluation result (`da6bcd5` `src/detect/manifest.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayJudgment {
    Skip,
    State {
        state: State,
        visible_idle: bool,
        visible_working: bool,
        visible_blocker: bool,
    },
}

fn rules_for(kind: Kind) -> Option<&'static [Rule]> {
    static CLAUDE_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static CODEX_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static BOB_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static COPILOT_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static AGY_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static MUSE_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static GROK_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static CURSOR_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static PI_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static GEMINI_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static DEVIN_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static CLINE_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static OPENCODE_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static KIMI_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static KIRO_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static DROID_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static AMP_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static HERMES_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static KILO_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static QODERCLI_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static QWEN_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static LETTA_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    static MAKI_RULES: OnceLock<Option<Vec<Rule>>> = OnceLock::new();
    let (cache, id, sources) = match kind {
        Kind::Claude => (&CLAUDE_RULES, "claude", CLAUDE),
        Kind::Codex => (&CODEX_RULES, "codex", CODEX),
        Kind::Pi => (&PI_RULES, "pi", PI),
        Kind::Gemini => (&GEMINI_RULES, "gemini", GEMINI),
        Kind::Devin => (&DEVIN_RULES, "devin", DEVIN),
        Kind::Cline => (&CLINE_RULES, "cline", CLINE),
        Kind::Opencode => (&OPENCODE_RULES, "opencode", OPENCODE),
        Kind::Kimi => (&KIMI_RULES, "kimi", KIMI),
        Kind::Kiro => (&KIRO_RULES, "kiro", KIRO),
        Kind::Droid => (&DROID_RULES, "droid", DROID),
        Kind::Amp => (&AMP_RULES, "amp", AMP),
        Kind::Hermes => (&HERMES_RULES, "hermes", HERMES),
        Kind::Kilo => (&KILO_RULES, "kilo", KILO),
        Kind::Qodercli => (&QODERCLI_RULES, "qodercli", QODERCLI),
        Kind::Qwen => (&QWEN_RULES, "qwen", QWEN),
        Kind::Letta => (&LETTA_RULES, "letta", LETTA),
        Kind::Maki => (&MAKI_RULES, "maki", MAKI),
        Kind::Bob => (&BOB_RULES, "bob", BOB),
        Kind::Copilot => (&COPILOT_RULES, "copilot", COPILOT),
        Kind::Agy => (&AGY_RULES, "agy", AGY),
        Kind::Muse => (&MUSE_RULES, "muse", MUSE),
        Kind::Grok => (&GROK_RULES, "grok", GROK),
        Kind::Cursor => (&CURSOR_RULES, "cursor", CURSOR),
        Kind::Omp | Kind::Mastracode => return None,
    };
    cache.get_or_init(|| compile(id, sources)).as_deref()
}

pub(crate) fn detect_extended(
    kind: Kind,
    lines: &[String],
    title: &str,
    progress: &str,
    extended_available: bool,
) -> Evidence {
    if matches!(kind, Kind::Claude | Kind::Codex) {
        return Evidence::None;
    }
    rules_for(kind).map_or(Evidence::None, |rules| {
        evaluate_extended(rules, lines, title, progress, extended_available)
    })
}

/// Canonical herdr display evaluation (`DEFAULT_KNOWN_AGENT_IDLE_FALLBACK` on no match).
pub(crate) fn detect_display_manifest(
    kind: Kind,
    lines: &[String],
    title: &str,
    progress: &str,
) -> DisplayJudgment {
    let Some(rules) = rules_for(kind) else {
        return DisplayJudgment::State {
            state: State::Unknown,
            visible_idle: false,
            visible_working: false,
            visible_blocker: false,
        };
    };
    let mut selected: Option<&Rule> = None;
    for rule in rules {
        if selected.is_some_and(|current| current.priority >= rule.priority) {
            continue;
        }
        let content = rule.region.text(lines, title, progress);
        if rule.gate.matches(&content, &content.to_lowercase()) {
            selected = Some(rule);
        }
    }
    match selected {
        None => DisplayJudgment::State {
            state: State::Idle,
            visible_idle: false,
            visible_working: false,
            visible_blocker: false,
        },
        Some(rule) if rule.skip_state_update => DisplayJudgment::Skip,
        Some(rule) => DisplayJudgment::State {
            state: rule.state,
            visible_idle: rule.visible_idle && rule.state == State::Idle,
            visible_working: rule.visible_working && rule.state == State::Working,
            visible_blocker: rule.visible_blocker && rule.state == State::Blocked,
        },
    }
}

#[derive(Deserialize)]
struct Manifest {
    id: String,
    rules: Vec<RawRule>,
}

fn default_unknown_state() -> State {
    State::Unknown
}

fn default_region() -> String {
    "whole_recent".to_owned()
}

#[derive(Deserialize)]
struct RawRule {
    id: String,
    #[serde(default = "default_unknown_state")]
    state: State,
    #[serde(default)]
    priority: i32,
    #[serde(default = "default_region")]
    region: String,
    #[serde(default)]
    visible_idle: bool,
    #[serde(default)]
    visible_working: bool,
    #[serde(default)]
    visible_blocker: bool,
    #[serde(default)]
    skip_state_update: bool,
    #[serde(flatten)]
    gate: RawGate,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawGate {
    contains: Vec<String>,
    regex: Vec<String>,
    line_regex: Vec<String>,
    all: Vec<RawGate>,
    any: Vec<RawGate>,
    not: Vec<RawGate>,
}

struct Rule {
    priority: i32,
    region: Region,
    gate: Gate,
    evidence: Evidence,
    state: State,
    visible_idle: bool,
    visible_working: bool,
    visible_blocker: bool,
    skip_state_update: bool,
}

fn compile(id: &str, sources: &[&str]) -> Option<Vec<Rule>> {
    let override_src = std::env::var_os("SODA_AGENT_DETECTION_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(std::path::PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME")
                        .map(|h| std::path::PathBuf::from(h).join(".config"))
                })
                .map(|c| c.join("sodashitsu/agent-detection"))
        })
        .and_then(|dir| {
            std::fs::read_to_string(dir.join(format!("{id}.toml")))
                .ok()
                .or_else(|| {
                    let alt = match id {
                        "agy" => Some("antigravity.toml"),
                        "copilot" => Some("github-copilot.toml"),
                        _ => None,
                    };
                    alt.and_then(|name| std::fs::read_to_string(dir.join(name)).ok())
                })
        });
    if let Some(over) = override_src
        && let Some(compiled) = compile_sources(id, &[over.as_str()])
    {
        return Some(compiled);
    }
    compile_sources(id, sources)
}

fn compile_sources(id: &str, sources: &[&str]) -> Option<Vec<Rule>> {
    const MAX_RULES_PER_MANIFEST: usize = 128;
    let mut ids = BTreeSet::new();
    let mut rules = Vec::new();
    for source in sources {
        let manifest = toml::from_str::<Manifest>(source).ok()?;
        let id_matches = manifest.id == id
            || (id == "agy" && manifest.id == "antigravity")
            || (id == "copilot" && manifest.id == "github-copilot");
        if !id_matches
            || manifest.rules.is_empty()
            || manifest.rules.len() > MAX_RULES_PER_MANIFEST
        {
            return None;
        }
        for raw in manifest.rules {
            if raw.id.trim().is_empty() || !ids.insert(raw.id) {
                return None;
            }
            if raw.skip_state_update
                && (raw.state != State::Unknown
                    || raw.visible_idle
                    || raw.visible_working
                    || raw.visible_blocker)
            {
                return None;
            }
            let evidence = match (
                raw.skip_state_update,
                raw.state,
                raw.visible_idle,
                raw.visible_working,
                raw.visible_blocker,
            ) {
                (false, State::Idle, true, _, _) => Evidence::ScreenIdle,
                (false, State::Working, _, true, _) => Evidence::ScreenWorking,
                (false, State::Blocked, _, _, true) => Evidence::ScreenBlocked,
                _ => Evidence::None,
            };
            rules.push(Rule {
                priority: raw.priority,
                region: Region::parse(&raw.region)?,
                gate: Gate::compile(raw.gate, false)?,
                evidence,
                state: raw.state,
                visible_idle: raw.visible_idle,
                visible_working: raw.visible_working,
                visible_blocker: raw.visible_blocker,
                skip_state_update: raw.skip_state_update,
            });
        }
    }
    Some(rules)
}

struct Gate {
    contains: Vec<String>,
    regex: Vec<Regex>,
    line_regex: Vec<Regex>,
    all: Vec<Gate>,
    any: Vec<Gate>,
    not: Vec<Gate>,
}
impl Gate {
    fn compile(raw: RawGate, inside_not: bool) -> Option<Self> {
        fn patterns(values: Vec<String>) -> Option<Vec<Regex>> {
            values
                .into_iter()
                .map(|value| Regex::new(&value).ok())
                .collect()
        }
        fn gates(values: Vec<RawGate>, inside_not: bool) -> Option<Vec<Gate>> {
            values
                .into_iter()
                .map(|gate| Gate::compile(gate, inside_not))
                .collect()
        }
        if raw
            .contains
            .iter()
            .chain(&raw.regex)
            .chain(&raw.line_regex)
            .any(String::is_empty)
            || (raw.contains.is_empty()
                && raw.regex.is_empty()
                && raw.line_regex.is_empty()
                && raw.all.is_empty()
                && raw.any.is_empty()
                && (!inside_not || raw.not.is_empty()))
        {
            return None;
        }
        Some(Self {
            contains: raw
                .contains
                .into_iter()
                .map(|value| value.to_lowercase())
                .collect(),
            regex: patterns(raw.regex)?,
            line_regex: patterns(raw.line_regex)?,
            all: gates(raw.all, false)?,
            any: gates(raw.any, false)?,
            not: gates(raw.not, true)?,
        })
    }

    fn matches(&self, content: &str, lower: &str) -> bool {
        self.contains.iter().all(|needle| lower.contains(needle))
            && self.regex.iter().all(|regex| regex.is_match(content))
            && self
                .line_regex
                .iter()
                .all(|regex| content.split('\n').any(|line| regex.is_match(line)))
            && self.all.iter().all(|gate| gate.matches(content, lower))
            && (self.any.is_empty() || self.any.iter().any(|gate| gate.matches(content, lower)))
            && !self.not.iter().any(|gate| gate.matches(content, lower))
    }
}

enum Region {
    Recent,
    Bottom(usize),
    BottomLines(usize),
    Top(usize),
    AbovePrompt,
    AbovePromptBox,
    PromptBoxBody,
    AfterLastHorizontalRule,
    AfterLastPromptMarker,
    BeforeCurrentPromptMarker,
    WholeRecentWithoutCurrentPromptMarker,
    CurrentPromptBlockMarker,
    AfterCurrentPromptBlockMarker,
    Title,
    Progress,
}
impl Region {
    fn parse(spec: &str) -> Option<Self> {
        let spec = spec.trim();
        Some(match spec {
            "whole_recent" => Self::Recent,
            "last_non_empty_above_prompt_box" => Self::AbovePrompt,
            "above_prompt_box" => Self::AbovePromptBox,
            "prompt_box_body" => Self::PromptBoxBody,
            "after_last_horizontal_rule" => Self::AfterLastHorizontalRule,
            "after_last_prompt_marker" => Self::AfterLastPromptMarker,
            "before_current_prompt_marker" => Self::BeforeCurrentPromptMarker,
            "whole_recent_without_current_prompt_marker" => {
                Self::WholeRecentWithoutCurrentPromptMarker
            }
            "current_prompt_block_marker" => Self::CurrentPromptBlockMarker,
            "after_current_prompt_block_marker" => Self::AfterCurrentPromptBlockMarker,
            "osc_title" => Self::Title,
            "osc_progress" => Self::Progress,
            _ => {
                if let Some(rest) = spec.strip_prefix("bottom_non_empty_lines(") {
                    let count: usize = rest.strip_suffix(')')?.parse().ok()?;
                    if !(1..=u16::MAX as usize).contains(&count) {
                        return None;
                    }
                    return Some(Self::Bottom(count));
                }
                if let Some(rest) = spec.strip_prefix("bottom_lines(") {
                    let count: usize = rest.strip_suffix(')')?.parse().ok()?;
                    if !(1..=u16::MAX as usize).contains(&count) {
                        return None;
                    }
                    return Some(Self::BottomLines(count));
                }
                if let Some(rest) = spec.strip_prefix("top_non_empty_lines(") {
                    let count: usize = rest.strip_suffix(')')?.parse().ok()?;
                    if !(1..=u16::MAX as usize).contains(&count) {
                        return None;
                    }
                    return Some(Self::Top(count));
                }
                return None;
            }
        })
    }

    fn text<'a>(&self, lines: &'a [String], title: &'a str, progress: &'a str) -> Cow<'a, str> {
        match self {
            Self::Recent => lines.join("\n").into(),
            Self::Title => title.into(),
            Self::Progress => progress.into(),
            Self::Bottom(count) => match lines
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, line)| !line.trim().is_empty())
                .take(*count)
                .last()
            {
                Some((start, _)) => lines[start..].join("\n").into(),
                None => "".into(),
            },
            Self::BottomLines(count) => {
                let start = lines.len().saturating_sub(*count);
                lines[start..].join("\n").into()
            }
            Self::Top(count) => match lines
                .iter()
                .enumerate()
                .filter(|(_, line)| !line.trim().is_empty())
                .take(*count)
                .last()
            {
                Some((end, _)) => lines[..=end].join("\n").into(),
                None => "".into(),
            },
            Self::AbovePrompt => {
                let top = prompt_box_top(lines).unwrap_or(lines.len());
                lines[..top]
                    .iter()
                    .rev()
                    .find(|line| !line.trim().is_empty())
                    .map_or("", String::as_str)
                    .into()
            }
            Self::AbovePromptBox => match prompt_box_top(lines) {
                Some(top) => lines[..top].join("\n").into(),
                None => lines.join("\n").into(),
            },
            Self::PromptBoxBody => match prompt_box_top(lines) {
                Some(top) => {
                    let end = (top + 1..lines.len())
                        .find(|&i| horizontal_rule(&lines[i]))
                        .unwrap_or(lines.len());
                    lines[top + 1..end].join("\n").into()
                }
                None => "".into(),
            },
            Self::AfterLastHorizontalRule => match lines.iter().rposition(|l| horizontal_rule(l)) {
                Some(idx) => lines[idx + 1..].join("\n").into(),
                None => lines.join("\n").into(),
            },
            Self::AfterLastPromptMarker => match lines.iter().rposition(|l| is_codex_prompt(l)) {
                Some(idx) => lines[idx + 1..].join("\n").into(),
                None => lines.join("\n").into(),
            },
            Self::BeforeCurrentPromptMarker => match current_codex_prompt_index(lines) {
                Some(idx) => lines[..idx].join("\n").into(),
                None => lines.join("\n").into(),
            },
            Self::WholeRecentWithoutCurrentPromptMarker => {
                if current_codex_prompt_index(lines).is_some() {
                    "".into()
                } else {
                    lines.join("\n").into()
                }
            }
            Self::CurrentPromptBlockMarker => match current_codex_prompt_index(lines) {
                Some(idx) => lines[..idx]
                    .iter()
                    .rev()
                    .find(|l| is_codex_block_marker(l))
                    .map_or("", String::as_str)
                    .into(),
                None => "".into(),
            },
            Self::AfterCurrentPromptBlockMarker => match current_codex_prompt_index(lines) {
                Some(idx) => match lines[..idx].iter().rposition(|l| is_codex_block_marker(l)) {
                    Some(block) => lines[block..].join("\n").into(),
                    None => "".into(),
                },
                None => "".into(),
            },
        }
    }
}

fn prompt_box_top(lines: &[String]) -> Option<usize> {
    lines
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, line)| horizontal_rule(line))
        .nth(1)
        .map(|(index, _)| index)
}

fn is_codex_prompt(line: &str) -> bool {
    line == "›" || line.starts_with("› ")
}

fn is_codex_block_marker(line: &str) -> bool {
    line.starts_with('•')
        || line.starts_with('■')
        || line.starts_with('✗')
        || line.starts_with('✓')
}

fn current_codex_prompt_index(lines: &[String]) -> Option<usize> {
    let prompt = lines.iter().rposition(|l| is_codex_prompt(l))?;
    if lines[prompt + 1..].iter().any(|l| is_codex_block_marker(l)) {
        return None;
    }
    Some(prompt)
}

fn horizontal_rule(line: &str) -> bool {
    let line = line.trim();
    let bars = line
        .chars()
        .take_while(|&character| character == '─')
        .count();
    bars >= 3 || bars > 0 && line.trim_start_matches('─').trim().is_empty()
}

#[cfg(test)]
fn evaluate(rules: &[Rule], lines: &[String], title: &str, progress: &str) -> Evidence {
    evaluate_extended(rules, lines, title, progress, true)
}
fn evaluate_extended(
    rules: &[Rule],
    lines: &[String],
    title: &str,
    progress: &str,
    extended_available: bool,
) -> Evidence {
    let mut selected: Option<&Rule> = None;
    for rule in rules {
        if !extended_available
            && matches!(&rule.region, Region::Bottom(count) if *count > crate::limits::SCREEN_ROWS)
        {
            continue;
        }
        if selected.is_some_and(|current| current.priority >= rule.priority) {
            continue;
        }
        let content = rule.region.text(lines, title, progress);
        // Joined blank rows contain separators, but no visible state evidence.
        if content.trim().is_empty() {
            continue;
        }
        if rule.gate.matches(&content, &content.to_lowercase()) {
            selected = Some(rule);
        }
    }
    selected.map_or(Evidence::None, |rule| rule.evidence)
}

#[cfg(test)]
mod tests;
