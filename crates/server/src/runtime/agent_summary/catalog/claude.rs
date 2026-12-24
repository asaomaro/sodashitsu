//! Use the Claude stream-json initialize metadata without a conversation turn.
use super::{MAX_BYTES, metadata};
use crate::runtime::agent_summary::executor::{clean_environment, process};
use serde_json::Value;
use sodashitsu_persist::operation::Context;
use std::{path::Path, process::Command};

const REQUEST_ID: &str = "sodashitsu-model-options";
const INITIALIZE: &[u8] = b"{\"type\":\"control_request\",\"request_id\":\"sodashitsu-model-options\",\"request\":{\"subtype\":\"initialize\"}}\n";

pub(super) fn read(context: &Context, executable: &Path) -> Option<Vec<metadata::Model>> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("soda-claude-model-options-");
    #[cfg(unix)]
    {
        use std::{fs::Permissions, os::unix::fs::PermissionsExt};
        builder.permissions(Permissions::from_mode(0o700));
    }
    let directory = builder.tempdir().ok()?;
    let mut command = Command::new(executable);
    clean_environment(&mut command);
    command
        .current_dir(directory.path())
        .env("DISABLE_AUTOUPDATER", "1")
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1");
    for key in [
        "HOME",
        "PWD",
        "USERPROFILE",
        "CLAUDE_CONFIG_DIR",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
    ] {
        command.env(key, directory.path());
    }
    command.args([
        "--print",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--no-session-persistence",
        "--setting-sources",
        "",
        "--settings",
        r#"{"disableAllHooks":true}"#,
        "--strict-mcp-config",
        "--mcp-config",
        r#"{"mcpServers":{}}"#,
        "--tools",
        "",
        "--disable-slash-commands",
        "--no-chrome",
    ]);
    let mut offset = 0;
    let mut result = None;
    process::capture_metadata(context, command, INITIALIZE, MAX_BYTES, |output| {
        while let Some(end) = output[offset..].iter().position(|byte| *byte == b'\n') {
            let next = offset + end + 1;
            let row = serde_json::from_slice::<Value>(&output[offset..next]);
            offset = next;
            let Ok(row) = row else {
                return true;
            };
            let reply = &row["response"];
            if row["type"] != "control_response" || reply["request_id"] != REQUEST_ID {
                continue;
            }
            if reply["subtype"] == "success" {
                result = metadata::models(&reply["response"]["models"], metadata::Format::Claude);
            }
            return true;
        }
        false
    })
    .ok()?;
    result
}
