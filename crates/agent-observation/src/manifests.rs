//! Additional agents use the fixed Herdr rules and Sodashitsu's additions.
//! Region and gate semantics adapt ManifestEngine.ts and Herdr's src/detect/manifest.rs
//! at da6bcd5969779bfe0396bcf89a8025d4375d611e (Apache-2.0, see third_party/herdr).
use crate::{Evidence, Kind, State};
use regex::Regex;
use serde::Deserialize;
use std::{borrow::Cow, collections::BTreeSet, sync::OnceLock};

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
pub(crate) fn detect_extended(
    kind: Kind,
    lines: &[String],
    title: &str,
    progress: &str,
    extended_available: bool,
) -> Evidence {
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
        _ => return Evidence::None,
    };
    cache
        .get_or_init(|| compile(id, sources))
        .as_ref()
        .map_or(Evidence::None, |rules| {
            evaluate_extended(rules, lines, title, progress, extended_available)
        })
}

#[derive(Deserialize)]
struct Manifest {
    id: String,
    rules: Vec<RawRule>,
}

#[derive(Deserialize)]
struct RawRule {
    id: String,
    state: State,
    priority: i32,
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
}

fn compile(id: &str, sources: &[&str]) -> Option<Vec<Rule>> {
    let mut ids = BTreeSet::new();
    let mut rules = Vec::new();
    for source in sources {
        let manifest = toml::from_str::<Manifest>(source).ok()?;
        if manifest.id != id || manifest.rules.is_empty() {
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
    AbovePrompt,
    Title,
    Progress,
}
impl Region {
    fn parse(spec: &str) -> Option<Self> {
        Some(match spec {
            "whole_recent" => Self::Recent,
            "last_non_empty_above_prompt_box" => Self::AbovePrompt,
            "osc_title" => Self::Title,
            "osc_progress" => Self::Progress,
            _ => {
                let count = spec
                    .strip_prefix("bottom_non_empty_lines(")?
                    .strip_suffix(')')?
                    .parse()
                    .ok()?;
                if !(1..=crate::limits::OBSERVATION_ROWS).contains(&count) {
                    return None;
                }
                Self::Bottom(count)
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
            Self::AbovePrompt => {
                let top = lines
                    .iter()
                    .enumerate()
                    .rev()
                    .filter(|(_, line)| horizontal_rule(line))
                    .nth(1)
                    .map_or(lines.len(), |(index, _)| index);
                lines[..top]
                    .iter()
                    .rev()
                    .find(|line| !line.trim().is_empty())
                    .map_or("", String::as_str)
                    .into()
            }
        }
    }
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
