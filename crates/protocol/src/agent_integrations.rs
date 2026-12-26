//! Read-only local agent integration status.
use serde::{Deserialize, Serialize};

pub const METHOD: &str = "agent_integrations_status";
pub const CHANGE_METHOD: &str = "agent_hook_change";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookKind {
    Claude,
    Codex,
    Copilot,
    Agy,
    Muse,
    Grok,
    Cursor,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookAction {
    Install,
    Uninstall,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookChange {
    pub kind: HookKind,
    pub action: HookAction,
}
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
    pub agy: AgentStatus,
    pub muse: AgentStatus,
    pub grok: AgentStatus,
    pub cursor: AgentStatus,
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
    fn strict_hook_change() {
        for kind in ["claude", "codex", "copilot", "agy", "muse", "grok", "cursor"] {
            for action in ["install", "uninstall"] {
                let good = serde_json::json!({"kind":kind, "action":action});
                assert!(serde_json::from_value::<HookChange>(good).is_ok());
            }
        }
        for bad in [
            serde_json::json!({"kind":"unknown", "action":"install"}),
            serde_json::json!({"kind":"agy", "action":"update"}),
            serde_json::json!({"kind":"agy", "action":"install", "path":"/tmp/x"}),
            serde_json::json!({"kind":"agy"}),
            serde_json::json!({"action":"install"}),
        ] {
            assert!(serde_json::from_value::<HookChange>(bad).is_err());
        }
    }
    #[test]
    fn strict_status() {
        let good = r#"{"agents":{"claude":{"cli":"detected","hook":"installed"},"codex":{"cli":"not_detected","hook":"needs_update"},"copilot":{"cli":"unknown","hook":"not_installed"},"agy":{"cli":"detected","hook":"not_installed"},"muse":{"cli":"unknown","hook":"not_installed"},"grok":{"cli":"unknown","hook":"not_installed"},"cursor":{"cli":"unknown","hook":"not_installed"}},"status_line":"none"}"#;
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
