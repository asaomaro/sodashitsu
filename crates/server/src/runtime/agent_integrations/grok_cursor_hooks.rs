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
    match inspect(root, provider) {
        Ok(0) => HookStatus::NotInstalled,
        Ok(1) => HookStatus::Installed,
        _ => HookStatus::Unknown,
    }
}
fn edit(mut root: Value, provider: Provider, install: bool) -> Result<Option<Value>, ()> {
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
                json!({"version":1,"hooks":{"sessionStart":[{"type":"command","command":"echo user"}],"afterAgentResponse":[{"command":"keep"}]},"other":1}),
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
