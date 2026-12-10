//! Fixed parent SessionStart entries for Grok and Cursor.
use serde_json::{Value, json};
use sodashitsu_protocol::agent_integrations::HookStatus;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub(in crate::runtime) enum Provider {
    Grok,
    Cursor,
}
impl Provider {
    fn command(self) -> &'static str {
        match self {
            Self::Grok => "sodactl agent report-hook --engine grok",
            Self::Cursor => "sodactl agent report-hook --engine cursor",
        }
    }
    fn entry(self) -> Value {
        match self {
            Self::Grok => json!({"type":"command","command":self.command(),"timeout":10}),
            Self::Cursor => json!({"type":"command","command":self.command()}),
        }
    }
    fn event(self) -> &'static str {
        match self {
            Self::Grok => "SessionStart",
            Self::Cursor => "sessionStart",
        }
    }
    fn suffix(self) -> &'static str {
        match self {
            Self::Grok => ".grok/hooks/soda-agent-report.json",
            Self::Cursor => ".cursor/hooks.json",
        }
    }
    fn filename(self) -> &'static str {
        match self {
            Self::Grok => "soda-agent-report.json",
            Self::Cursor => "hooks.json",
        }
    }
    fn children(self) -> &'static [&'static str] {
        match self {
            Self::Grok => &[".grok", "hooks"],
            Self::Cursor => &[".cursor"],
        }
    }
}
fn owned(value: &Value, provider: Provider) -> bool {
    value
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|s| {
            let mut actual = s.split_ascii_whitespace();
            provider
                .command()
                .split_ascii_whitespace()
                .all(|expected| actual.next() == Some(expected))
        })
}
const CURSOR_AFTER: &str = "sodactl agent report-hook --engine cursor --after";
const CURSOR_SUBAGENT_STOP: &str = "sodactl agent report-hook --engine cursor --subagent-stop";
fn cursor_after() -> Value {
    json!({"type":"command","command":CURSOR_AFTER})
}
fn cursor_subagent_stop() -> Value {
    json!({"type":"command","command":CURSOR_SUBAGENT_STOP})
}

fn cursor_inspect(root: &Value) -> Result<(bool, bool, bool), ()> {
    let obj = root.as_object().ok_or(())?;
    if !obj
        .get("version")
        .and_then(Value::as_f64)
        .is_some_and(|v| v.is_finite() && v >= 1.0 && v.fract() == 0.0)
    {
        return Err(());
    }
    let Some(hooks) = obj.get("hooks") else {
        return Ok((false, false, false));
    };
    let hooks = hooks.as_object().ok_or(())?;
    let mut present = [false, false, false];
    for (index, (event, entry)) in [
        ("sessionStart", Provider::Cursor.entry()),
        ("afterAgentResponse", cursor_after()),
        ("subagentStop", cursor_subagent_stop()),
    ]
    .into_iter()
    .enumerate()
    {
        let Some(items) = hooks.get(event) else {
            continue;
        };
        for item in items.as_array().ok_or(())? {
            if !item.is_object() {
                return Err(());
            }
            if owned(item, Provider::Cursor) {
                if *item != entry || present[index] {
                    return Err(());
                }
                present[index] = true;
            }
        }
    }
    Ok((present[0], present[1], present[2]))
}
fn cursor_edit(mut root: Value, install: bool) -> Result<Option<Value>, ()> {
    let (start, after, stop) = cursor_inspect(&root)?;
    if (install && start && after && stop) || (!install && !start && !after && !stop) {
        return Ok(None);
    }
    let hooks = root
        .as_object_mut()
        .ok_or(())?
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or(())?;
    for (event, entry, present) in [
        ("sessionStart", Provider::Cursor.entry(), start),
        ("afterAgentResponse", cursor_after(), after),
        ("subagentStop", cursor_subagent_stop(), stop),
    ] {
        if install && !present {
            hooks
                .entry(event)
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .ok_or(())?
                .push(entry);
        } else if !install && present {
            hooks
                .get_mut(event)
                .and_then(Value::as_array_mut)
                .ok_or(())?
                .retain(|item| *item != entry);
        }
    }
    Ok(Some(root))
}
fn inspect(root: &Value, provider: Provider) -> Result<usize, ()> {
    let root = root.as_object().ok_or(())?;
    let Some(hooks) = root.get("hooks") else {
        return Ok(0);
    };
    let hooks = hooks.as_object().ok_or(())?;
    let Some(items) = hooks.get(provider.event()) else {
        return Ok(0);
    };
    let items = items.as_array().ok_or(())?;
    let mut count = 0;
    for item in items {
        let obj = item.as_object().ok_or(())?;
        match provider {
            Provider::Cursor => {
                if owned(item, provider) {
                    if *item != provider.entry() {
                        return Err(());
                    }
                    count += 1;
                }
            }
            Provider::Grok => {
                let commands = obj.get("hooks").and_then(Value::as_array).ok_or(())?;
                for command in commands {
                    if !command.is_object() {
                        return Err(());
                    }
                    if owned(command, provider) {
                        if *command != provider.entry() || obj.contains_key("matcher") {
                            return Err(());
                        }
                        count += 1;
                    }
                }
            }
        }
    }
    if count > 1 {
        return Err(());
    }
    Ok(count)
}
pub(super) fn classify(root: &Value, provider: Provider) -> HookStatus {
    if matches!(provider, Provider::Cursor) {
        return match cursor_inspect(root) {
            Ok((true, true, true)) => HookStatus::Installed,
            Ok((false, false, false)) => HookStatus::NotInstalled,
            Ok(_) => HookStatus::NeedsUpdate,
            Err(()) => HookStatus::Unknown,
        };
    }
    match inspect(root, provider) {
        Ok(0) => HookStatus::NotInstalled,
        Ok(1) => HookStatus::Installed,
        _ => HookStatus::Unknown,
    }
}
fn edit(mut root: Value, provider: Provider, install: bool) -> Result<Option<Value>, ()> {
    if matches!(provider, Provider::Cursor) {
        return cursor_edit(root, install);
    }
    let count = inspect(&root, provider)?;
    if (install && count == 1) || (!install && count == 0) {
        return Ok(None);
    }
    let obj = root.as_object_mut().ok_or(())?;
    let hooks = obj
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or(())?;
    let items = hooks
        .entry(provider.event())
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or(())?;
    if install {
        items.push(match provider {
            Provider::Grok => json!({"hooks":[provider.entry()]}),
            Provider::Cursor => provider.entry(),
        });
    } else {
        match provider {
            Provider::Cursor => items.retain(|v| *v != provider.entry()),
            Provider::Grok => items.retain_mut(|group| {
                let plain = group.as_object().is_some_and(|o| o.len() == 1);
                let commands = group
                    .get_mut("hooks")
                    .and_then(Value::as_array_mut)
                    .expect("validated");
                let before = commands.len();
                commands.retain(|v| *v != provider.entry());
                !(plain && before != commands.len() && commands.is_empty())
            }),
        }
    }
    Ok(Some(root))
}
fn parent<'a>(
    ctx: &'a sodashitsu_persist::operation::Context,
    path: &Path,
    provider: Provider,
    install: bool,
) -> sodashitsu_persist::Result<Option<sodashitsu_persist::file::ParentDir<'a>>> {
    use sodashitsu_persist::{Error, Kind, Stage, file::ParentDir};
    let invalid = || Error::new(Kind::ConditionChanged, Stage::Operation);
    let mut home = path;
    for _ in 0..=provider.children().len() {
        home = home.parent().ok_or_else(invalid)?;
    }
    if !home.is_absolute() || path != home.join(provider.suffix()) {
        return Err(invalid());
    }
    let mut directory = ParentDir::open(ctx, home)?;
    for name in provider.children() {
        directory = if install {
            ParentDir::create_child_private(ctx, &directory, Path::new(name))?.0
        } else {
            match ParentDir::open_child(ctx, &directory, Path::new(name)) {
                Ok(dir) => dir,
                Err(e) if e.kind == Kind::Io(std::io::ErrorKind::NotFound) => return Ok(None),
                Err(e) => return Err(e),
            }
        };
    }
    Ok(Some(directory))
}
pub(in crate::runtime) async fn change(
    pool: sodashitsu_persist::operation::OperationPool,
    path: PathBuf,
    provider: Provider,
    grant: crate::runtime::lifecycle::ConnectionGrant,
    install: bool,
) -> Result<super::statusline_workflow::ResultValue, super::statusline_workflow::Failure> {
    use super::statusline_owner::{Phase, settle};
    use super::statusline_workflow::{Failure, ResultValue};
    use sodashitsu_persist::{Error, Kind, Stage};
    use sodashitsu_protocol::json::{self, Limits};
    const MAX: usize = 256 * 1024;
    let op = pool
        .start(std::time::Duration::from_secs(8), move |ctx| {
            let invalid = || Error::new(Kind::ConditionChanged, Stage::Operation);
            ctx.ensure_live()?;
            grant.check().map_err(|_| invalid())?;
            let Some(parent) = parent(ctx, &path, provider, install)? else {
                return Ok(false);
            };
            let name = Path::new(provider.filename());
            let before = super::statusline_storage::snapshot(ctx, &parent, name, MAX)?;
            let root = match before.bytes.as_deref() {
                None if !install => return Ok(false),
                None if matches!(provider, Provider::Cursor) => json!({"version":1}),
                None => json!({}),
                Some(bytes) => json::parse(
                    bytes,
                    Limits {
                        input_bytes: MAX,
                        max_depth: 32,
                        max_nodes: 16384,
                        ..Limits::default()
                    },
                )
                .map_err(|_| invalid())?,
            };
            let Some(after) = edit(root, provider, install).map_err(|_| invalid())? else {
                return Ok(false);
            };
            let bytes = serde_json::to_vec(&after).map_err(|_| invalid())?;
            if bytes.len() > MAX {
                return Err(invalid());
            }
            super::statusline_storage::replace(ctx, &parent, name, &before, &bytes, MAX, &grant)?;
            Ok(true)
        })
        .map_err(|_| Failure::Busy)?;
    match settle(op).await {
        Phase::Done(Ok(true)) => Ok(ResultValue::Committed),
        Phase::Done(Ok(false)) => Ok(ResultValue::Unchanged),
        Phase::Done(Err(e)) if e.effect == sodashitsu_persist::TargetEffect::None => {
            Err(Failure::Changed)
        }
        Phase::Rejected => Err(Failure::Changed),
        _ => Err(Failure::Unknown),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_preserves_user_hooks_and_rejects_owned_conflicts() {
        for (provider, before) in [
            (
                Provider::Grok,
                json!({"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"echo user"}]}],"Stop":[{"hooks":[]} ]},"other":1}),
            ),
            (
                Provider::Cursor,
                json!({"version":1,"hooks":{"sessionStart":[{"type":"command","command":"echo user"}],"afterAgentResponse":[{"command":"keep"}],"subagentStop":[{"command":"keep-stop"}]},"other":1}),
            ),
        ] {
            assert_eq!(classify(&before, provider), HookStatus::NotInstalled);
            let installed = edit(before.clone(), provider, true).unwrap().unwrap();
            assert_eq!(classify(&installed, provider), HookStatus::Installed);
            assert!(edit(installed.clone(), provider, true).unwrap().is_none());
            assert_eq!(edit(installed, provider, false).unwrap().unwrap(), before);
            let mut bad = provider.entry();
            bad["command"] = json!(format!("{} --extra", provider.command()));
            let bad = match provider {
                Provider::Grok => json!({"hooks":{"SessionStart":[{"hooks":[bad]}]}}),
                Provider::Cursor => json!({"hooks":{"sessionStart":[bad]}}),
            };
            assert_eq!(classify(&bad, provider), HookStatus::Unknown);
            assert!(edit(bad, provider, true).is_err());
        }
        let bad =
            json!({"hooks":{"SessionStart":[{"matcher":"*","hooks":[Provider::Grok.entry()]}]}});
        assert_eq!(classify(&bad, Provider::Grok), HookStatus::Unknown);
    }
    #[test]
    fn cursor_update_requires_valid_version_and_preserves_unrelated() {
        let start = Provider::Cursor.entry();
        let before = json!({"version":2,"hooks":{"sessionStart":[start],"afterAgentResponse":[{"command":"echo user"}],"subagentStop":[{"command":"keep"}]},"setting":"keep"});
        assert_eq!(classify(&before, Provider::Cursor), HookStatus::NeedsUpdate);
        let updated = edit(before.clone(), Provider::Cursor, true)
            .unwrap()
            .unwrap();
        assert_eq!(classify(&updated, Provider::Cursor), HookStatus::Installed);
        assert_eq!(updated["version"], 2);
        assert_eq!(
            updated["hooks"]["subagentStop"],
            json!([{"command":"keep"}, cursor_subagent_stop()])
        );
        assert!(
            edit(updated.clone(), Provider::Cursor, true)
                .unwrap()
                .is_none()
        );
        let removed = edit(updated, Provider::Cursor, false).unwrap().unwrap();
        assert_eq!(
            removed["hooks"]["afterAgentResponse"],
            json!([{"command":"echo user"}])
        );
        assert_eq!(
            removed["hooks"]["subagentStop"],
            json!([{"command":"keep"}])
        );
        for invalid in [
            json!({}),
            json!({"version":0}),
            json!({"version":1.5}),
            json!({"version":"1"}),
        ] {
            assert_eq!(classify(&invalid, Provider::Cursor), HookStatus::Unknown);
            assert!(edit(invalid, Provider::Cursor, true).is_err());
        }
        let fresh = edit(json!({"version":1}), Provider::Cursor, true)
            .unwrap()
            .unwrap();
        assert_eq!(classify(&fresh, Provider::Cursor), HookStatus::Installed);
    }
    #[tokio::test]
    async fn fixed_parents_reject_intermediate_symlinks_without_outside_creation() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::{os::unix::fs::symlink, time::Duration};
        for provider in [Provider::Grok, Provider::Cursor] {
            for index in 0..provider.children().len() {
                let base = std::env::temp_dir().join(format!(
                    "soda-hook-symlink-{}",
                    sodashitsu_domain::new_id().unwrap()
                ));
                let home = base.join("home");
                let outside = base.join("outside");
                std::fs::create_dir_all(&home).unwrap();
                std::fs::create_dir(&outside).unwrap();
                let mut prefix = home.clone();
                for child in &provider.children()[..index] {
                    prefix.push(child);
                    std::fs::create_dir(&prefix).unwrap();
                }
                symlink(&outside, prefix.join(provider.children()[index])).unwrap();
                let path = home.join(provider.suffix());
                let result = OperationPool::new()
                    .start(Duration::from_secs(2), move |ctx| {
                        parent(ctx, &path, provider, true).map(|_| ())
                    })
                    .unwrap()
                    .wait()
                    .await;
                assert!(matches!(result, Outcome::Finished(Err(_))));
                assert!(std::fs::read_dir(&outside).unwrap().next().is_none());
                std::fs::remove_dir_all(base).unwrap();
            }
        }
    }

    #[tokio::test]
    async fn missing_uninstall_does_not_create_any_parent() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::time::Duration;
        for provider in [Provider::Grok, Provider::Cursor] {
            let home = std::env::temp_dir().join(format!(
                "soda-hook-missing-{}",
                sodashitsu_domain::new_id().unwrap()
            ));
            std::fs::create_dir(&home).unwrap();
            let path = home.join(provider.suffix());
            let result = OperationPool::new()
                .start(Duration::from_secs(2), move |ctx| {
                    parent(ctx, &path, provider, false).map(|value| value.is_none())
                })
                .unwrap()
                .wait()
                .await;
            assert!(matches!(result, Outcome::Finished(Ok(true))));
            assert!(!home.join(provider.children()[0]).exists());
            std::fs::remove_dir_all(home).unwrap();
        }
    }
}
