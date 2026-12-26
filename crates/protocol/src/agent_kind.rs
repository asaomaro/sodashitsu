//! Fixed interactive and observed agent kinds.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Pi,
    Claude,
    Codex,
    Gemini,
    Cursor,
    Devin,
    Agy,
    Cline,
    Opencode,
    Copilot,
    Kimi,
    Kiro,
    Droid,
    Amp,
    Grok,
    Hermes,
    Kilo,
    Qodercli,
    Qwen,
    Letta,
    Maki,
    Muse,
    Bob,
    Omp,
    Mastracode,
}

impl AgentKind {
    pub const ALL: [Self; 25] = [
        Self::Pi,
        Self::Claude,
        Self::Codex,
        Self::Gemini,
        Self::Cursor,
        Self::Devin,
        Self::Agy,
        Self::Cline,
        Self::Opencode,
        Self::Copilot,
        Self::Kimi,
        Self::Kiro,
        Self::Droid,
        Self::Amp,
        Self::Grok,
        Self::Hermes,
        Self::Kilo,
        Self::Qodercli,
        Self::Qwen,
        Self::Letta,
        Self::Maki,
        Self::Muse,
        Self::Bob,
        Self::Omp,
        Self::Mastracode,
    ];
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == name)
    }
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pi => "pi",
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
            Self::Cursor => "cursor",
            Self::Devin => "devin",
            Self::Agy => "agy",
            Self::Cline => "cline",
            Self::Opencode => "opencode",
            Self::Copilot => "copilot",
            Self::Kimi => "kimi",
            Self::Kiro => "kiro",
            Self::Droid => "droid",
            Self::Amp => "amp",
            Self::Grok => "grok",
            Self::Hermes => "hermes",
            Self::Kilo => "kilo",
            Self::Qodercli => "qodercli",
            Self::Qwen => "qwen",
            Self::Letta => "letta",
            Self::Maki => "maki",
            Self::Muse => "muse",
            Self::Bob => "bob",
            Self::Omp => "omp",
            Self::Mastracode => "mastracode",
        }
    }
    pub const fn executable(self) -> &'static str {
        match self {
            Self::Pi => "pi",
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
            Self::Cursor => "cursor-agent",
            Self::Devin => "devin",
            Self::Agy => "agy",
            Self::Cline => "cline",
            Self::Opencode => "opencode",
            Self::Copilot => "copilot",
            Self::Kimi => "kimi",
            Self::Kiro => "kiro-cli",
            Self::Droid => "droid",
            Self::Amp => "amp",
            Self::Grok => "grok",
            Self::Hermes => "hermes",
            Self::Kilo => "kilo",
            Self::Qodercli => "qodercli",
            Self::Qwen => "qwen",
            Self::Letta => "letta",
            Self::Maki => "maki",
            Self::Muse => "muse",
            Self::Bob => "bob",
            Self::Omp => "omp",
            Self::Mastracode => "mastracode",
        }
    }
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pi => "Pi",
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Gemini => "Gemini CLI",
            Self::Cursor => "Cursor Agent",
            Self::Devin => "Devin CLI",
            Self::Agy => "Antigravity CLI",
            Self::Cline => "Cline",
            Self::Opencode => "OpenCode",
            Self::Copilot => "GitHub Copilot CLI",
            Self::Kimi => "Kimi Code CLI",
            Self::Kiro => "Kiro CLI",
            Self::Droid => "Droid",
            Self::Amp => "Amp",
            Self::Grok => "Grok CLI",
            Self::Hermes => "Hermes Agent",
            Self::Kilo => "Kilo Code CLI",
            Self::Qodercli => "Qoder CLI",
            Self::Qwen => "Qwen Code",
            Self::Letta => "Letta Code",
            Self::Maki => "Maki",
            Self::Muse => "Muse Code",
            Self::Bob => "Bob Shell",
            Self::Omp => "Oh My Pi",
            Self::Mastracode => "Mastra Code",
        }
    }
    pub const fn full_lifecycle_hook_authority(self) -> bool {
        matches!(
            self,
            Self::Pi
                | Self::Omp
                | Self::Mastracode
                | Self::Opencode
                | Self::Kilo
                | Self::Kimi
        )
    }
}

impl From<crate::agent_report::Engine> for AgentKind {
    fn from(engine: crate::agent_report::Engine) -> Self {
        match engine {
            crate::agent_report::Engine::Claude => Self::Claude,
            crate::agent_report::Engine::Codex => Self::Codex,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_kinds_round_trip_and_have_unique_names() {
        for (index, kind) in AgentKind::ALL.into_iter().enumerate() {
            assert_eq!(AgentKind::parse(kind.as_str()), Some(kind));
            assert_eq!(
                serde_json::from_str::<AgentKind>(&serde_json::to_string(&kind).unwrap()).unwrap(),
                kind
            );
            assert!(
                !AgentKind::ALL[..index]
                    .iter()
                    .any(|other| other.as_str() == kind.as_str()
                        || other.executable() == kind.executable())
            );
        }
        assert_eq!(AgentKind::Cursor.executable(), "cursor-agent");
        assert_eq!(AgentKind::Kiro.executable(), "kiro-cli");
        assert_eq!(AgentKind::parse("shell"), None);
    }
}
