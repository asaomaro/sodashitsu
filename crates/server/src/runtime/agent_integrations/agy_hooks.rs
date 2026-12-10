//! Fixed AGY SessionStart entry. This module never interprets other providers.
use serde_json::{Value, json};
use sodashitsu_protocol::agent_integrations::HookStatus;

const COMMAND: &str = "sodactl agent report-hook --engine agy";
fn entry() -> Value {
    json!({"type":"command", "command":COMMAND})
}

// An unfamiliar report-hook entry is a conflict, never a candidate for removal.
fn conflict(v: &Value) -> bool {
    v.get("command")
        .and_then(Value::as_str)
        .is_some_and(|s| s.contains("sodactl agent report-hook"))
        && *v != entry()
}
pub(super) fn classify(root: &Value) -> HookStatus {
    let Some(root) = root.as_object() else {
        return HookStatus::Unknown;
    };
    let Some(ns) = root.get("sodashitsu") else {
        return HookStatus::NotInstalled;
    };
    let Some(ns) = ns.as_object() else {
        return HookStatus::Unknown;
    };
    if ns.get("enabled").is_some_and(|v| !v.is_boolean()) {
        return HookStatus::Unknown;
    }
    let Some(starts) = ns.get("SessionStart") else {
        return HookStatus::NotInstalled;
    };
    let Some(starts) = starts.as_array() else {
        return HookStatus::Unknown;
    };
    if starts.iter().any(|v| !v.is_object() || conflict(v)) {
        return HookStatus::Unknown;
    }
    let count = starts.iter().filter(|v| **v == entry()).count();
    if count > 1 {
        return HookStatus::Unknown;
    }
    if count == 1 {
        HookStatus::Installed
    } else {
        HookStatus::NotInstalled
    }
}

// Refuses install in a disabled namespace; preserves all unrelated JSON.
pub(super) fn edit(mut root: Value, install: bool) -> Result<Option<Value>, ()> {
    let status = classify(&root);
    if status == HookStatus::Unknown {
        return Err(());
    }
    let obj = root.as_object_mut().ok_or(())?;
    if !install && !obj.contains_key("sodashitsu") {
        return Ok(None);
    }
    let ns = obj
        .entry("sodashitsu")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or(())?;
    if install && ns.get("enabled") == Some(&Value::Bool(false)) {
        return Err(());
    }
    if !install && !ns.contains_key("SessionStart") {
        return Ok(None);
    }
    let starts = ns
        .entry("SessionStart")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or(())?;
    let pos = starts.iter().position(|v| *v == entry());
    match (install, pos) {
        (true, None) => starts.push(entry()),
        (false, Some(i)) => {
            starts.remove(i);
        }
        _ => return Ok(None),
    }
    Ok(Some(root))
}

// Anchor the two fixed children at HOME; never resolve an intermediate link.
fn config_parent<'a>(
    ctx: &'a sodashitsu_persist::operation::Context,
    path: &std::path::Path,
    install: bool,
) -> sodashitsu_persist::Result<Option<sodashitsu_persist::file::ParentDir<'a>>> {
    use sodashitsu_persist::{Error, Kind, Stage, file::ParentDir};
    use std::path::Path;
    let invalid = || Error::new(Kind::ConditionChanged, Stage::Operation);
    let home = path
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .ok_or_else(invalid)?;
    if !home.is_absolute() || path != home.join(".gemini/config/hooks.json") {
        return Err(invalid());
    }
    let home = ParentDir::open(ctx, home)?;
    let mut current = home;
    for name in [".gemini", "config"] {
        let name = Path::new(name);
        current = if install {
            ParentDir::create_child_private(ctx, &current, name)?.0
        } else {
            match ParentDir::open_child(ctx, &current, name) {
                Ok(child) => child,
                Err(error) if error.kind == Kind::Io(std::io::ErrorKind::NotFound) => {
                    return Ok(None);
                }
                Err(error) => return Err(error),
            }
        };
    }
    Ok(Some(current))
}

pub(in crate::runtime) async fn change(
    pool: sodashitsu_persist::operation::OperationPool,
    path: std::path::PathBuf,
    grant: crate::runtime::lifecycle::ConnectionGrant,
    install: bool,
) -> Result<super::statusline_workflow::ResultValue, super::statusline_workflow::Failure> {
    use super::statusline_owner::{Phase, settle};
    use super::statusline_storage;
    use super::statusline_workflow::{Failure, ResultValue};
    use sodashitsu_persist::{Error, Kind, Stage};
    use sodashitsu_protocol::json::{self, Limits};
    const MAX: usize = 256 * 1024;
    let op = pool
        .start(std::time::Duration::from_secs(8), move |ctx| {
            let invalid = || Error::new(Kind::ConditionChanged, Stage::Operation);
            ctx.ensure_live()?;
            grant.check().map_err(|_| invalid())?;
            let name = std::path::Path::new("hooks.json");
            let Some(parent) = config_parent(ctx, &path, install)? else {
                return Ok(false);
            };
            let before = statusline_storage::snapshot(ctx, &parent, name, MAX)?;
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
            statusline_storage::replace(ctx, &parent, name, &before, &bytes, MAX, &grant)?;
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
    async fn fixed_parent_rejects_intermediate_symlink_without_outside_creation() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::os::unix::fs::symlink;
        use std::time::Duration;
        let base = std::env::temp_dir().join(format!(
            "soda-agy-symlink-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let home = base.join("home");
        let outside = base.join("outside");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir(&outside).unwrap();
        symlink(&outside, home.join(".gemini")).unwrap();
        let target = home.join(".gemini/config/hooks.json");
        let result = OperationPool::new()
            .start(Duration::from_secs(2), move |ctx| {
                config_parent(ctx, &target, true).map(|_| ())
            })
            .unwrap()
            .wait()
            .await;
        assert!(matches!(result, Outcome::Finished(Err(_))));
        assert!(!outside.join("config").exists());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[tokio::test]
    async fn missing_uninstall_does_not_create_any_parent() {
        use sodashitsu_persist::operation::{OperationPool, Outcome};
        use std::time::Duration;
        let home = std::env::temp_dir().join(format!(
            "soda-agy-missing-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::create_dir(&home).unwrap();
        let target = home.join(".gemini/config/hooks.json");
        let result = OperationPool::new()
            .start(Duration::from_secs(2), move |ctx| {
                config_parent(ctx, &target, false).map(|value| value.is_none())
            })
            .unwrap()
            .wait()
            .await;
        assert!(matches!(result, Outcome::Finished(Ok(true))));
        assert!(!home.join(".gemini").exists());
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn edit_preserves_user_fields_and_is_idempotent() {
        let before = json!({"other":{"SessionStart":[{"command":"echo other"}]},
            "sodashitsu":{"enabled":true,"metadata":"keep","SessionStart":[{"type":"command","command":"echo user"}],"Stop":[1]}});
        assert_eq!(classify(&before), HookStatus::NotInstalled);
        let installed = edit(before.clone(), true).unwrap().unwrap();
        assert_eq!(classify(&installed), HookStatus::Installed);
        assert_eq!(installed["other"], before["other"]);
        assert_eq!(
            installed["sodashitsu"]["Stop"],
            before["sodashitsu"]["Stop"]
        );
        assert_eq!(installed["sodashitsu"]["metadata"], "keep");
        assert!(edit(installed.clone(), true).unwrap().is_none());
        assert_eq!(edit(installed, false).unwrap().unwrap(), before);
        assert!(edit(before, false).unwrap().is_none());
    }

    #[test]
    fn disabled_namespace_retains_entry_and_removal_is_allowed() {
        let before = json!({"sodashitsu":{"enabled":false,"SessionStart":[entry(), {"type":"command","command":"echo user"}]},"other":{"keep":1}});
        assert_eq!(classify(&before), HookStatus::Installed);
        assert!(edit(before.clone(), true).is_err());
        let removed = edit(before.clone(), false).unwrap().unwrap();
        assert_eq!(removed["sodashitsu"]["enabled"], false);
        assert_eq!(
            removed["sodashitsu"]["SessionStart"],
            json!([{"type":"command","command":"echo user"}])
        );
        assert_eq!(removed["other"], before["other"]);
        assert_eq!(classify(&removed), HookStatus::NotInstalled);
        assert!(edit(removed, true).is_err());
    }

    #[test]
    fn unknown_owned_entry_duplicates_and_bad_shapes_are_rejected() {
        for value in [
            json!({"sodashitsu":{"SessionStart":[{"type":"command","command":"sodactl agent report-hook --engine agy --extra"}]}}),
            json!({"sodashitsu":{"SessionStart":[entry(),entry()]}}),
            json!({"sodashitsu":{"enabled":"false","SessionStart":[entry()]}}),
            json!({"sodashitsu":{"SessionStart":{}}}),
        ] {
            assert_eq!(classify(&value), HookStatus::Unknown);
            assert!(edit(value.clone(), true).is_err());
            assert!(edit(value, false).is_err());
        }
    }
}
