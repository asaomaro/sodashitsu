//! Fixed Muse SessionStart entry; no caller-controlled paths or commands.
use serde_json::{Value, json};
use sodashitsu_protocol::agent_integrations::HookStatus;
const COMMAND: &str = "sodactl agent report-hook --engine muse";
fn entry() -> Value {
    json!({"type":"command","command":COMMAND,"timeout":5})
}

fn inspect(root: &Value) -> Result<usize, ()> {
    let root = root.as_object().ok_or(())?;
    if root.get("schema_version").is_some_and(|v| v != &json!(1)) {
        return Err(());
    }
    let Some(hooks) = root.get("hooks") else {
        return Ok(0);
    };
    let hooks = hooks.as_object().ok_or(())?;
    let Some(groups) = hooks.get("SessionStart") else {
        return Ok(0);
    };
    let groups = groups.as_array().ok_or(())?;
    let mut count = 0;
    for group in groups {
        let group = group.as_object().ok_or(())?;
        let commands = group.get("hooks").and_then(Value::as_array).ok_or(())?;
        for command in commands {
            let item = command.as_object().ok_or(())?;
            if item
                .get("command")
                .and_then(Value::as_str)
                .is_some_and(|v| v.contains("sodactl agent report-hook --engine muse"))
            {
                if command != &entry() || group.contains_key("matcher") {
                    return Err(());
                }
                count += 1;
            }
        }
    }
    if count > 1 {
        return Err(());
    }
    Ok(count)
}
pub(super) fn classify(root: &Value) -> HookStatus {
    match inspect(root) {
        Ok(0) => HookStatus::NotInstalled,
        Ok(1) => HookStatus::Installed,
        _ => HookStatus::Unknown,
    }
}
pub(super) fn edit(mut root: Value, install: bool) -> Result<Option<Value>, ()> {
    let count = inspect(&root)?;
    if install && count == 1 {
        if root.get("schema_version").is_some() {
            return Ok(None);
        }
        root.as_object_mut()
            .ok_or(())?
            .insert("schema_version".into(), json!(1));
        return Ok(Some(root));
    }
    if !install && count == 0 {
        return Ok(None);
    }
    let root = root.as_object_mut().ok_or(())?;
    if install {
        root.entry("schema_version").or_insert(json!(1));
    }
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or(())?;
    let groups = hooks
        .entry("SessionStart")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or(())?;
    if install {
        groups.push(json!({"hooks":[entry()]}));
    } else {
        groups.retain_mut(|group| {
            let plain = group.as_object().is_some_and(|o| o.len() == 1);
            let commands = group
                .get_mut("hooks")
                .and_then(Value::as_array_mut)
                .expect("validated by inspect");
            let before = commands.len();
            commands.retain(|v| v != &entry());
            !(plain && before != commands.len() && commands.is_empty())
        });
    }
    Ok(Some(root.clone().into()))
}

fn parent<'a>(
    ctx: &'a sodashitsu_persist::operation::Context,
    anchor: &std::path::Path,
    default: bool,
    install: bool,
) -> sodashitsu_persist::Result<Option<sodashitsu_persist::file::ParentDir<'a>>> {
    use sodashitsu_persist::{Error, Kind, Stage, file::ParentDir};
    use std::path::Path;
    if !anchor.is_absolute() {
        return Err(Error::new(Kind::InvalidPath, Stage::Open));
    }
    let mut directory = if !default && install {
        ParentDir::create_private(ctx, anchor)?
    } else {
        match ParentDir::open(ctx, anchor) {
            Ok(parent) => parent,
            Err(error) if !install && error.kind == Kind::Io(std::io::ErrorKind::NotFound) => {
                return Ok(None);
            }
            Err(error) => return Err(error),
        }
    };
    for name in if default {
        &[".config", "muse"][..]
    } else {
        &["muse"][..]
    } {
        directory = if install {
            ParentDir::create_child_private(ctx, &directory, Path::new(name))?.0
        } else {
            match ParentDir::open_child(ctx, &directory, Path::new(name)) {
                Ok(child) => child,
                Err(error) if error.kind == Kind::Io(std::io::ErrorKind::NotFound) => {
                    return Ok(None);
                }
                Err(error) => return Err(error),
            }
        };
    }
    Ok(Some(directory))
}

pub(in crate::runtime) async fn change(
    pool: sodashitsu_persist::operation::OperationPool,
    anchor: (std::path::PathBuf, bool),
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
            let Some(parent) = parent(ctx, &anchor.0, anchor.1, install)? else {
                return Ok(false);
            };
            let name = std::path::Path::new("settings.json");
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
            let Some(after) = edit(root, install).map_err(|_| invalid())? else {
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
    #[tokio::test]
    async fn symlinked_fixed_child_never_creates_outside() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::{os::unix::fs::symlink, time::Duration};
        let home = std::env::temp_dir().join(format!(
            "soda-muse-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let outside = std::env::temp_dir().join(format!(
            "soda-muse-outside-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::create_dir(&home).unwrap();
        std::fs::create_dir(&outside).unwrap();
        symlink(&outside, home.join(".config")).unwrap();
        let source = home.clone();
        let result = OperationPool::new()
            .start(Duration::from_secs(2), move |ctx| {
                parent(ctx, &source, true, true).map(|_| ())
            })
            .unwrap()
            .wait()
            .await;
        assert!(matches!(result, Outcome::Finished(Err(_))));
        assert!(!outside.join("muse").exists());
        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(outside).unwrap();
    }
    #[test]
    fn preserves_unrelated_settings_and_rejects_conflicting_schema() {
        let original = json!({"schema_version":1,"model":"keep","managed_hooks_env_vars":["CI_TOKEN"],"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"echo other"}]}],"Stop":[]}});
        let installed = edit(original.clone(), true).unwrap().unwrap();
        assert_eq!(classify(&installed), HookStatus::Installed);
        assert!(edit(installed.clone(), true).unwrap().is_none());
        assert_eq!(edit(installed, false).unwrap().unwrap(), original);
        assert!(edit(json!({"schema_version":2}), true).is_err());
    }
    #[test]
    fn initialize_missing_schema_and_reject_owned_conflict() {
        let installed = edit(json!({"model":"keep"}), true).unwrap().unwrap();
        assert_eq!(installed["schema_version"], 1);
        let conflict = json!({"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"sodactl agent report-hook --engine muse --unknown","timeout":5}]}]}});
        assert_eq!(classify(&conflict), HookStatus::Unknown);
        assert!(edit(conflict, true).is_err());
    }
}
