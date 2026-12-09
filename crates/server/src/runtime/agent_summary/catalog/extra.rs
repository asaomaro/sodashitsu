//! Bounded metadata-only readers for additional summary runners.
use super::{MAX_BYTES, metadata};
use crate::runtime::agent_summary::executor::{oneshot, process};
use serde_json::{Value, json};
use sodashitsu_persist::operation::Context;
use sodashitsu_protocol::agent_summary::RunnerKind;
use std::{collections::HashSet, io::Write};

pub(super) fn read(context: &Context, kind: RunnerKind) -> Option<Vec<metadata::Model>> {
    let directory = tempfile::Builder::new()
        .prefix("soda-summary-models-")
        .tempdir()
        .ok()?;
    let mut command = oneshot::catalog_command(context, kind, directory.path()).ok()?;
    let (request, followup) = match kind {
        RunnerKind::Muse => {
            command
                .env("MUSE_NO_AUTO_UPDATE", "1")
                .env("MUSE_LOGIN", "0")
                .args(["serve", "--disable-shell", "--disable-write"]);
            (
                format!(
                    "{}\n",
                    json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"sodashitsu","version":"1"}}})
                ),
                format!(
                    "{}\n{}\n",
                    json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
                    json!({"jsonrpc":"2.0","id":2,"method":"model/list","params":{}})
                ),
            )
        }
        RunnerKind::Grok => {
            command.args(["agent", "--no-leader", "stdio"]);
            (
                format!(
                    "{}\n",
                    json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false},"clientInfo":{"name":"sodashitsu","version":"1"}}})
                ),
                format!(
                    "{}\n",
                    json!({"jsonrpc":"2.0","id":2,"method":"_x.ai/models/list","params":{}})
                ),
            )
        }
        RunnerKind::Agy => {
            command.arg("models");
            (String::new(), String::new())
        }
        RunnerKind::Cursor => {
            command.arg("--list-models");
            (String::new(), String::new())
        }
        _ => return None,
    };
    let mut offset = 0;
    let mut reply = None;
    let mut initialized = false;
    let stream = matches!(kind, RunnerKind::Muse | RunnerKind::Grok);
    let bytes = process::capture_exchange(
        context,
        command,
        request.as_bytes(),
        MAX_BYTES,
        !stream,
        |output, input| {
            if !stream {
                return false;
            }
            while let Some(end) = output[offset..].iter().position(|b| *b == b'\n') {
                let next = offset + end + 1;
                let row: Value = match serde_json::from_slice(&output[offset..next]) {
                    Ok(v) => v,
                    Err(_) => return true,
                };
                offset = next;
                if row["id"] == 1 {
                    if initialized
                        || row.get("error").is_some_and(|v| !v.is_null())
                        || row.get("result").is_none()
                    {
                        return true;
                    }
                    initialized = true;
                    if input.write_all(followup.as_bytes()).is_err() {
                        return true;
                    }
                } else if row["id"] == 2 && initialized {
                    reply = Some(row);
                    return true;
                }
            }
            false
        },
    )
    .ok()?;
    let mut rows = Vec::new();
    match kind {
        RunnerKind::Muse => {
            let reply = reply?;
            if reply.get("error").is_some_and(|error| !error.is_null()) {
                return None;
            }
            for item in reply["result"]["models"].as_array()? {
                let id = item["modelId"].as_str()?;
                let label = item["displayLabel"].as_str().unwrap_or(id);
                let levels: Vec<String> = item["variants"]
                    .as_array()
                    .map(|v| {
                        v.iter()
                            .filter_map(|v| v.as_str().or_else(|| v["value"].as_str()))
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                rows.push(metadata::candidate(kind, id, label, &levels)?);
            }
        }
        RunnerKind::Grok => {
            let reply = reply?;
            if reply.get("error").is_some_and(|error| !error.is_null()) {
                return None;
            }
            if truthy(&reply["result"]["error"]) {
                return None;
            }
            for item in reply["result"]["result"]["availableModels"].as_array()? {
                let id = item["modelId"].as_str()?;
                let label = item["name"].as_str().unwrap_or(id);
                let levels: Vec<String> =
                    if item["_meta"]["supportsReasoningEffort"].as_bool() == Some(true) {
                        item["_meta"]["reasoningEfforts"]
                            .as_array()
                            .map(|v| {
                                v.iter()
                                    .filter_map(|v| v.as_str().or_else(|| v["value"].as_str()))
                                    .map(str::to_owned)
                                    .collect()
                            })
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                rows.push(metadata::candidate(kind, id, label, &levels)?);
            }
        }
        RunnerKind::Agy => {
            for line in std::str::from_utf8(&bytes).ok()?.lines() {
                let (id, label) = line.split_once('\t')?;
                let levels = ["low", "medium", "high"]
                    .into_iter()
                    .filter(|level| id.ends_with(&format!("-{level}")))
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                rows.push(metadata::candidate(kind, id, label, &levels)?);
            }
        }
        RunnerKind::Cursor => {
            let clean = strip_ansi(std::str::from_utf8(&bytes).ok()?);
            for line in clean.lines() {
                let Some((id, label)) = line.split_once(" - ") else {
                    continue;
                };
                let label = label
                    .trim()
                    .trim_end_matches(" (current, default)")
                    .trim_end_matches(" (current)")
                    .trim_end_matches(" (default)");
                rows.push(metadata::candidate(kind, id.trim(), label, &[])?);
            }
        }
        _ => return None,
    }
    if rows.len() > metadata::MAX_ROWS {
        return None;
    }
    let mut seen = HashSet::new();
    rows.retain(|row| seen.insert(row.id.clone()));
    Some(rows)
}
fn strip_ansi(input: &str) -> String {
    let mut result = String::new();
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
        } else {
            result.push(c);
        }
    }
    result
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(v) => *v,
        Value::Number(v) => v.as_f64().is_some_and(|n| n != 0.0),
        Value::String(v) => !v.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn metadata_exchange_waits_for_the_first_reply_before_sending_next() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::{process::Command, time::Duration};
        let pool = OperationPool::new();
        let operation = pool.start(Duration::from_secs(5), move |context| {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", "IFS= read -r first; [ \"$first\" = start ] || exit 1; printf 'ready\\n'; IFS= read -r second; [ \"$second\" = next ] || exit 1; printf 'done\\n'"]);
            let mut sent = false;
            Ok(process::capture_exchange(context, command, b"start\n", 1024, false, |bytes, input| {
                if !sent && bytes.windows(6).any(|part| part == b"ready\n") {
                    input.write_all(b"next\n").unwrap(); sent = true;
                }
                bytes.windows(5).any(|part| part == b"done\n")
            }))
        }).unwrap();
        match operation.wait().await {
            Outcome::Finished(Ok(Ok(bytes))) => assert!(bytes.ends_with(b"done\n")),
            _ => panic!("metadata exchange failed"),
        }
    }

    #[tokio::test]
    async fn metadata_nonstream_does_not_accept_a_failed_childs_stdout() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::{process::Command, time::Duration};
        let pool = OperationPool::new();
        let operation = pool
            .start(Duration::from_secs(5), move |context| {
                let mut command = Command::new("/bin/sh");
                command.args(["-c", "printf 'model\\tlabel\\n'; exit 1"]);
                Ok(process::capture_exchange(
                    context,
                    command,
                    b"",
                    1024,
                    true,
                    |_, _| false,
                ))
            })
            .unwrap();
        assert!(matches!(
            operation.wait().await,
            Outcome::Finished(Ok(Err(_)))
        ));
    }

    #[test]
    fn ansi_and_error_projection_are_bounded() {
        assert_eq!(
            strip_ansi("\u{1b}[32mmodel - Model (current)\u{1b}[0m"),
            "model - Model (current)"
        );
        assert!(!truthy(&Value::Null));
        assert!(!truthy(&json!("")));
        assert!(truthy(&json!({"message":"failure"})));
    }
}
