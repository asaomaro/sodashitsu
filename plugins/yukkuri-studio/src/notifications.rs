use crate::now_iso;
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Debug)]
pub struct PaneScope {
    pub id: String,
    pub tab_id: String,
    pub project_dir: String,
    pub is_virtual: bool,
}

pub fn send_notification_with<F>(
    root: &Path,
    project: &Value,
    source: Option<&PaneScope>,
    available: &[PaneScope],
    change: &str,
    server_url: Option<&str>,
    mut run: F,
) -> Value
where
    F: FnMut(&[&str]) -> std::result::Result<String, (String, String)>,
{
    let Some(a) = project.get("assignment").filter(|v| v.is_object()) else {
        return json!({ "status": "unassigned", "change": change });
    };
    let name = a.get("name").and_then(Value::as_str).unwrap_or("");
    let pane_id = a.get("paneId").and_then(Value::as_str).unwrap_or("");
    let status = a.get("status").and_then(Value::as_str).unwrap_or("");
    if name.is_empty() || pane_id.is_empty() || status != "submitted" {
        return json!({ "status": "unassigned", "change": change });
    }

    let root_str = root.to_string_lossy();
    let result: std::result::Result<(), (&str, Option<String>)> = (|| {
        let src = source.ok_or(("scope", None))?;
        if src.tab_id.is_empty() || src.project_dir != root_str.as_ref() {
            return Err(("scope", None));
        }
        let target_tab = a
            .get("tabId")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(&src.tab_id);
        let target = available
            .iter()
            .find(|p| p.id == pane_id)
            .ok_or(("scope", None))?;
        if target.is_virtual
            || target.tab_id != target_tab
            || target.project_dir != root_str.as_ref()
        {
            return Err(("scope", None));
        }
        let url = server_url
            .filter(|s| !s.is_empty())
            .ok_or(("endpoint", None))?;

        let get_out = run(&["agent", "get", name, "--url", url])
            .map_err(|(_, stderr)| ("cli", Some(stderr)))?;
        let get_json: Value = serde_json::from_str(&get_out).map_err(|_| ("cli", None))?;
        let agent = get_json.get("agent").ok_or(("scope", None))?;
        let kind = a.get("kind").and_then(Value::as_str).unwrap_or("");
        if agent.get("paneId").and_then(Value::as_str) != Some(pane_id)
            || agent.get("tabId").and_then(Value::as_str) != Some(target_tab)
            || agent.get("kind").and_then(Value::as_str) != Some(kind)
            || agent.get("name").and_then(Value::as_str) != Some(name)
        {
            return Err(("scope", None));
        }
        let instance_id = agent
            .get("instanceId")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or(("scope", None))?;

        let expected = json!({
            "paneId": pane_id,
            "instanceId": instance_id,
            "tabId": target_tab,
            "projectDir": root_str.as_ref(),
            "name": name,
        })
        .to_string();
        let title = project.get("title").and_then(Value::as_str).unwrap_or("");
        let pid = project.get("id").and_then(Value::as_str).unwrap_or("");
        let library_path = root.join(".yukkuri-studio/library.json");
        let text = format!(
            "Yukkuri Studioで利用者が制作「{title}」を更新しました。制作ID: {pid}\n変更: {change}\n{} の該当制作を読み直し、最新の工程・レビュー結果に従って作業してください。公開・アップロードは利用者の明示指示を待ってください。",
            library_path.display()
        );
        run(&[
            "agent", "prompt", name, &text, "--url", url, "--expect", &expected,
        ])
        .map_err(|(_, stderr)| ("cli", Some(stderr)))?;
        Ok(())
    })();

    match result {
        Ok(()) => json!({ "status": "sent", "change": change, "at": now_iso() }),
        Err((kind, stderr)) => {
            let mut code = match kind {
                "scope" => "担当エージェントが元の制作タブにいません".to_owned(),
                "endpoint" => "通知先サーバが設定されていません".to_owned(),
                _ => "sodactlで通知できませんでした".to_owned(),
            };
            if let Some(err_text) = stderr
                && let Ok(parsed) = serde_json::from_str::<Value>(&err_text)
                && let Some(c) = parsed
                    .get("error")
                    .and_then(|e| e.get("code"))
                    .and_then(Value::as_str)
            {
                let clean: String = c
                    .chars()
                    .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                    .take(80)
                    .collect();
                if !clean.is_empty() {
                    code.push_str(&format!(" ({clean})"));
                }
            }
            json!({ "status": "failed", "change": change, "at": now_iso(), "error": code })
        }
    }
}

pub fn send_notification(
    root: &Path,
    project: &Value,
    source: Option<&PaneScope>,
    available: &[PaneScope],
    change: &str,
) -> Value {
    let url = std::env::var("SODA_SERVER_URL").ok();
    send_notification_with(
        root,
        project,
        source,
        available,
        change,
        url.as_deref(),
        |args| {
            let mut cmd = Command::new("sodactl");
            cmd.args(args)
                .current_dir(root)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            if let Some(ref u) = url {
                cmd.env("SODACTL_URL", u);
            }
            let output = cmd.output().map_err(|e| (e.to_string(), String::new()))?;
            if output.status.success() {
                Ok(String::from_utf8_lossy(&output.stdout).into_owned())
            } else {
                Err((
                    format!("exit {}", output.status),
                    String::from_utf8_lossy(&output.stderr).into_owned(),
                ))
            }
        },
    )
}
