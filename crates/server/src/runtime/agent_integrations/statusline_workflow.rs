//! Two-phase statusline installation and restoration owned across caller departure.
use super::{
    statusline_command as command, statusline_edit as edit,
    statusline_owner::{Phase, settle},
    statusline_plan as plan,
    statusline_state::{self, State},
    statusline_storage as storage,
};
use crate::runtime::lifecycle::ConnectionGrant;
use sodashitsu_persist::{file::ParentDir, operation::OperationPool};
use sodashitsu_protocol::statusline_wrap::{self, Sidecar};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

const TIME: Duration = Duration::from_secs(8);
const SETTINGS_MAX: usize = 256 * 1024;
#[derive(Clone)]
pub struct Paths {
    pub settings: PathBuf,
    pub sidecar: PathBuf,
}
#[derive(Debug)]
pub enum Failure {
    Busy,
    Invalid,
    Detached,
    Changed,
    Partial,
    Unknown,
}
pub enum ResultValue {
    Committed,
    Unchanged,
}
fn parts(path: &Path) -> Result<(&Path, &Path), Failure> {
    if !path.is_absolute() {
        return Err(Failure::Invalid);
    }
    Ok((
        path.parent().ok_or(Failure::Invalid)?,
        Path::new(path.file_name().ok_or(Failure::Invalid)?),
    ))
}
fn result<T>(p: Phase<T>) -> Result<T, Failure> {
    match p {
        Phase::Done(Ok(v)) => Ok(v),
        Phase::Done(Err(e)) if e.effect == sodashitsu_persist::TargetEffect::None => {
            Err(Failure::Changed)
        }
        Phase::Rejected => Err(Failure::Changed),
        _ => Err(Failure::Unknown),
    }
}
fn gate(
    ctx: &sodashitsu_persist::operation::Context,
    grant: &ConnectionGrant,
) -> sodashitsu_persist::Result<()> {
    ctx.ensure_live()?;
    grant.check().map_err(|_| {
        sodashitsu_persist::Error::new(
            sodashitsu_persist::Kind::ConditionChanged,
            sodashitsu_persist::Stage::Operation,
        )
    })
}
pub(super) fn private_side<'a>(
    ctx: &'a sodashitsu_persist::operation::Context,
    parent: &ParentDir<'a>,
    name: &Path,
) -> sodashitsu_persist::Result<storage::Snapshot> {
    let invalid = || {
        sodashitsu_persist::Error::new(
            sodashitsu_persist::Kind::ConditionChanged,
            sodashitsu_persist::Stage::Stat,
        )
    };
    if parent.metadata(ctx)?.mode & 0o777 != 0o700 {
        return Err(invalid());
    }
    let value = storage::snapshot(ctx, parent, name, statusline_wrap::MAX_SIDECAR_BYTES)?;
    if value
        .metadata
        .is_some_and(|m| m.mode & 0o777 != 0o600 || m.links != 1)
    {
        return Err(invalid());
    }
    Ok(value)
}

pub async fn install(
    pool: OperationPool,
    paths: Paths,
    grant: ConnectionGrant,
) -> Result<ResultValue, Failure> {
    let read_paths = paths.clone();
    let read_grant = grant.clone();
    let read = pool
        .start(TIME, move |ctx| {
            gate(ctx, &read_grant)?;
            let (settings_parent, settings_name) = parts(&read_paths.settings).map_err(|_| {
                sodashitsu_persist::Error::new(
                    sodashitsu_persist::Kind::InvalidPath,
                    sodashitsu_persist::Stage::Open,
                )
            })?;
            let (side_parent, side_name) = parts(&read_paths.sidecar).map_err(|_| {
                sodashitsu_persist::Error::new(
                    sodashitsu_persist::Kind::InvalidPath,
                    sodashitsu_persist::Stage::Open,
                )
            })?;
            let settings_parent = ParentDir::create_private(ctx, settings_parent)?;
            let side_parent = ParentDir::create_private(ctx, side_parent)?;
            Ok((
                storage::snapshot(ctx, &settings_parent, settings_name, SETTINGS_MAX)?,
                private_side(ctx, &side_parent, side_name)?,
            ))
        })
        .map_err(|_| Failure::Busy)?;
    let (before, side_before) = result(settle(read).await)?;
    let old_side: Option<Sidecar> = match &side_before.bytes {
        Some(bytes) => Some(statusline_wrap::decode_sidecar(bytes).map_err(|_| Failure::Invalid)?),
        None => None,
    };
    let status =
        statusline_state::classify(before.bytes.as_deref(), old_side.as_ref(), &paths.sidecar);
    match status.state {
        State::Installed => return Ok(ResultValue::Unchanged),
        State::Detached => return Err(Failure::Detached),
        State::Invalid => return Err(Failure::Invalid),
        _ => {}
    }
    let (installed, sidecar) = if status.state == State::Recoverable {
        let s = old_side.ok_or(Failure::Invalid)?;
        (s.installed_text.as_bytes().to_vec(), s)
    } else {
        let text = match before.bytes.as_deref() {
            None => "{}",
            Some(b) if b.is_empty() => "{}",
            Some(b) => std::str::from_utf8(b).map_err(|_| Failure::Invalid)?,
        };
        let object = edit::scan(text).map_err(|_| Failure::Invalid)?;
        let (raw, _, _) =
            edit::installed_value(text, &object, "placeholder").map_err(|_| Failure::Invalid)?;
        let original = if let Some(raw) = &raw {
            Some(serde_json::from_str(raw).map_err(|_| Failure::Invalid)?)
        } else {
            None
        };
        let arg = statusline_wrap::encode_best(original, raw, Some(before.bytes.as_deref()))
            .map_err(|_| Failure::Invalid)?;
        let cmd = command::command(&arg, &paths.sidecar).map_err(|_| Failure::Invalid)?;
        plan::install(before.bytes.as_deref(), &cmd).map_err(|_| Failure::Invalid)?
    };
    if installed.len() > SETTINGS_MAX {
        return Err(Failure::Invalid);
    }
    if side_before.bytes.is_none() {
        let bytes = serde_json::to_vec(&sidecar).map_err(|_| Failure::Invalid)?;
        if bytes.len() > statusline_wrap::MAX_SIDECAR_BYTES {
            return Err(Failure::Invalid);
        }
        let p = paths.sidecar.clone();
        let expected = side_before;
        let g = grant.clone();
        let operation = pool
            .start(TIME, move |ctx| {
                gate(ctx, &g)?;
                let (parent, name) = parts(&p).map_err(|_| {
                    sodashitsu_persist::Error::new(
                        sodashitsu_persist::Kind::InvalidPath,
                        sodashitsu_persist::Stage::Open,
                    )
                })?;
                let parent = ParentDir::open(ctx, parent)?;
                storage::replace(
                    ctx,
                    &parent,
                    name,
                    &expected,
                    &bytes,
                    statusline_wrap::MAX_SIDECAR_BYTES,
                    &g,
                )
            })
            .map_err(|_| Failure::Busy)?;
        result(settle(operation).await)?;
    }
    let side_bytes = serde_json::to_vec(&sidecar).map_err(|_| Failure::Partial)?;
    let p = paths.settings.clone();
    let side_path = paths.sidecar.clone();
    let g = grant;
    let operation = pool
        .start(TIME, move |ctx| {
            gate(ctx, &g)?;
            let invalid = || {
                sodashitsu_persist::Error::new(
                    sodashitsu_persist::Kind::InvalidPath,
                    sodashitsu_persist::Stage::Open,
                )
            };
            let (side_parent, side_name) = parts(&side_path).map_err(|_| invalid())?;
            let side_parent = ParentDir::open(ctx, side_parent)?;
            if private_side(ctx, &side_parent, side_name)?.bytes.as_deref()
                != Some(side_bytes.as_slice())
            {
                return Err(sodashitsu_persist::Error::new(
                    sodashitsu_persist::Kind::IdentityChanged,
                    sodashitsu_persist::Stage::Commit,
                ));
            }
            let (parent, name) = parts(&p).map_err(|_| invalid())?;
            let parent = ParentDir::open(ctx, parent)?;
            storage::replace(ctx, &parent, name, &before, &installed, SETTINGS_MAX, &g)
        })
        .map_err(|_| Failure::Partial)?;
    match result(settle(operation).await) {
        Ok(()) => Ok(ResultValue::Committed),
        Err(Failure::Unknown) => Err(Failure::Unknown),
        Err(_) => Err(Failure::Partial),
    }
}

pub async fn uninstall(
    pool: OperationPool,
    paths: Paths,
    grant: ConnectionGrant,
) -> Result<ResultValue, Failure> {
    let p = paths.clone();
    let read_grant = grant.clone();
    let read = pool
        .start(TIME, move |ctx| {
            gate(ctx, &read_grant)?;
            let invalid = || {
                sodashitsu_persist::Error::new(
                    sodashitsu_persist::Kind::InvalidPath,
                    sodashitsu_persist::Stage::Open,
                )
            };
            let (settings_parent, settings_name) = parts(&p.settings).map_err(|_| invalid())?;
            let (side_parent, side_name) = parts(&p.sidecar).map_err(|_| invalid())?;
            let settings_parent = match ParentDir::open(ctx, settings_parent) {
                Ok(parent) => parent,
                Err(e) if e.kind == sodashitsu_persist::Kind::Io(std::io::ErrorKind::NotFound) => {
                    return Ok(None);
                }
                Err(e) => return Err(e),
            };
            let settings = storage::snapshot(ctx, &settings_parent, settings_name, SETTINGS_MAX)?;
            let side = match ParentDir::open(ctx, side_parent) {
                Ok(parent) => private_side(ctx, &parent, side_name)?,
                Err(e) if e.kind == sodashitsu_persist::Kind::Io(std::io::ErrorKind::NotFound) => {
                    storage::Snapshot {
                        metadata: None,
                        bytes: None,
                    }
                }
                Err(e) => return Err(e),
            };
            Ok(Some((settings, side)))
        })
        .map_err(|_| Failure::Busy)?;
    let Some((before, side_before)) = result(settle(read).await)? else {
        return Ok(ResultValue::Unchanged);
    };
    let side = match &side_before.bytes {
        Some(bytes) => Some(statusline_wrap::decode_sidecar(bytes).map_err(|_| Failure::Invalid)?),
        None => None,
    };
    let status = statusline_state::classify(before.bytes.as_deref(), side.as_ref(), &paths.sidecar);
    match status.state {
        State::None | State::Detached => return Ok(ResultValue::Unchanged),
        State::Invalid => return Err(Failure::Invalid),
        State::Recoverable => {
            let p = paths.sidecar.clone();
            let g = grant.clone();
            let cleanup = pool
                .start(TIME, move |ctx| {
                    gate(ctx, &g)?;
                    let (parent, name) = parts(&p).map_err(|_| {
                        sodashitsu_persist::Error::new(
                            sodashitsu_persist::Kind::InvalidPath,
                            sodashitsu_persist::Stage::Open,
                        )
                    })?;
                    let parent = ParentDir::open(ctx, parent)?;
                    if private_side(ctx, &parent, name)? != side_before {
                        return Err(sodashitsu_persist::Error::new(
                            sodashitsu_persist::Kind::IdentityChanged,
                            sodashitsu_persist::Stage::Cleanup,
                        ));
                    }
                    storage::remove(ctx, &parent, name, &side_before, &g)
                })
                .map_err(|_| Failure::Busy)?;
            result(settle(cleanup).await)?;
            return Ok(ResultValue::Committed);
        }
        State::Installed => {}
    }
    let text = before.bytes.as_deref().ok_or(Failure::Invalid)?;
    let cmd = status.installed_command.ok_or(Failure::Invalid)?;
    let restore = if let Some(side) = &side {
        plan::uninstall(text, side, &cmd)
    } else {
        plan::uninstall_inline(text, &status.original.ok_or(Failure::Invalid)?, &cmd)
    }
    .map_err(|_| Failure::Invalid)?;
    if matches!(&restore, plan::Restore::Write(bytes) if bytes.len() > SETTINGS_MAX) {
        return Err(Failure::Invalid);
    }
    if restore == plan::Restore::Unchanged {
        return Ok(ResultValue::Unchanged);
    }
    let path = paths.settings.clone();
    let g = grant.clone();
    let operation = pool
        .start(TIME, move |ctx| {
            gate(ctx, &g)?;
            let (p, name) = parts(&path).map_err(|_| {
                sodashitsu_persist::Error::new(
                    sodashitsu_persist::Kind::InvalidPath,
                    sodashitsu_persist::Stage::Open,
                )
            })?;
            let parent = ParentDir::open(ctx, p)?;
            match restore {
                plan::Restore::Write(bytes) => {
                    storage::replace(ctx, &parent, name, &before, &bytes, SETTINGS_MAX, &g)
                }
                plan::Restore::Remove => storage::remove(ctx, &parent, name, &before, &g),
                plan::Restore::Unchanged => Ok(()),
            }
        })
        .map_err(|_| Failure::Busy)?;
    result(settle(operation).await)?;
    if side_before.metadata.is_some() {
        let side_path = paths.sidecar.clone();
        let cleanup = pool
            .start(TIME, move |ctx| {
                gate(ctx, &grant)?;
                let (p, name) = parts(&side_path).map_err(|_| {
                    sodashitsu_persist::Error::new(
                        sodashitsu_persist::Kind::InvalidPath,
                        sodashitsu_persist::Stage::Open,
                    )
                })?;
                let parent = ParentDir::open(ctx, p)?;
                if private_side(ctx, &parent, name)? != side_before {
                    return Err(sodashitsu_persist::Error::new(
                        sodashitsu_persist::Kind::IdentityChanged,
                        sodashitsu_persist::Stage::Cleanup,
                    ));
                }
                storage::remove(ctx, &parent, name, &side_before, &grant)
            })
            .map_err(|_| Failure::Partial)?;
        match result(settle(cleanup).await) {
            Ok(()) => {}
            Err(Failure::Unknown) => return Err(Failure::Unknown),
            Err(_) => return Err(Failure::Partial),
        }
    }
    Ok(ResultValue::Committed)
}
