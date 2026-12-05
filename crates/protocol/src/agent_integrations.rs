//! Read-only local agent integration status.
use serde::{Deserialize, Serialize};

pub const METHOD: &str = "agent_integrations_status";
pub const REQUEST_BYTES: usize = 2048;
pub const REPLY_BYTES: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliStatus {
    Detected,
    NotDetected,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookStatus {
    Installed,
    NeedsUpdate,
    NotInstalled,
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentStatus {
    pub cli: CliStatus,
    pub hook: HookStatus,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agents {
    pub claude: AgentStatus,
    pub codex: AgentStatus,
    pub copilot: AgentStatus,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    pub agents: Agents,
    pub status_line: crate::statusline_wrap::State,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_status() {
        let good = r#"{"agents":{"claude":{"cli":"detected","hook":"installed"},"codex":{"cli":"not_detected","hook":"needs_update"},"copilot":{"cli":"unknown","hook":"not_installed"}},"status_line":"none"}"#;
        assert!(serde_json::from_str::<Status>(good).is_ok());
        for bad in [
            good.replace("detected", "maybe"),
            good.replace("\"hook\":\"installed\"", "\"other\":1"),
            good.replace("\"agents\":", "\"extra\":0,\"agents\":"),
        ] {
            assert!(serde_json::from_str::<Status>(&bad).is_err());
        }
    }
}
