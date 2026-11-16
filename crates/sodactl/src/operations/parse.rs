use super::*;
use sodashitsu_apps::{ExtensionKey, IdPrefix, OperationName};
use sodashitsu_protocol::json::{self as native, Limits};
use std::collections::BTreeMap;
fn invalid() -> Failure {
    Failure::input("invalid plugin operation arguments")
}
/// Only current explicit flags; values and JSON are never echoed in errors.
pub(super) fn parse(args: &[OsString]) -> Result<Parsed, Failure> {
    if !matches(args) || args.len() > 20 {
        return Err(invalid());
    }
    let values = args
        .iter()
        .map(|v| v.to_str().ok_or_else(invalid))
        .collect::<Result<Vec<_>, _>>()?;
    let action = values[1];
    let position = match action {
        "call" => 4,
        "operations" | "operation" => 3,
        _ => return Err(invalid()),
    };
    if values.len() < position {
        return Err(invalid());
    }
    let mut flags = BTreeMap::new();
    let (pairs, remainder) = values[position..].as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(invalid());
    }
    for pair in pairs {
        if !matches!(
            pair[0],
            "--url"
                | "--ca-file"
                | "--pane"
                | "--tab"
                | "--workspace"
                | "--instance"
                | "--params"
                | "--operation-id"
        ) || flags.insert(pair[0], pair[1]).is_some()
        {
            return Err(invalid());
        }
    }
    let (url, ca) = client::server(
        flags.remove("--url").ok_or_else(invalid)?,
        flags.remove("--ca-file").map(std::path::Path::new),
    )?;
    if action == "operation" {
        if !flags.is_empty() {
            return Err(invalid());
        }
        let id = Id::parse(values[2]).map_err(|_| invalid())?;
        return Ok(Parsed {
            url,
            ca,
            request: Request::Known(id),
        });
    }
    let key = ExtensionKey::parse(values[2]).map_err(|_| invalid())?;
    let mut primary = None;
    for (flag, kind) in [
        ("--pane", "pane"),
        ("--tab", "tab"),
        ("--workspace", "workspace"),
    ] {
        if let Some(id) = flags.remove(flag) {
            if primary.is_some() {
                return Err(invalid());
            }
            IdPrefix::parse(id).map_err(|_| invalid())?;
            primary = Some((kind, id));
        }
    }
    let instance = flags.remove("--instance");
    if let Some(value) = instance {
        IdPrefix::parse(value).map_err(|_| invalid())?;
    }
    let (kind, id, filter) = match (primary, instance) {
        (Some((kind, id)), instance) => (kind, id, instance),
        (None, Some(instance)) => ("instance", instance, None),
        _ => return Err(invalid()),
    };
    let target = Selector::from_value(json!({"kind":kind,"id":id,"instance_id":filter}))
        .map_err(|_| invalid())?;
    let request = if action == "operations" {
        if !flags.is_empty() {
            return Err(invalid());
        }
        Request::List {
            key: key.as_str().into(),
            target,
        }
    } else {
        OperationName::parse(values[3]).map_err(|_| invalid())?;
        let raw = flags.remove("--params").ok_or_else(invalid)?;
        let params = native::parse(
            raw.as_bytes(),
            Limits {
                input_bytes: 64 * 1024,
                output_bytes: 64 * 1024,
                max_depth: 8,
                max_nodes: 4096,
            },
        )
        .map_err(|_| invalid())?;
        let supplied = flags
            .remove("--operation-id")
            .map(Id::parse)
            .transpose()
            .map_err(|_| invalid())?;
        if !flags.is_empty() || !params.is_object() {
            return Err(invalid());
        }
        let call_id = match supplied {
            Some(id) => id,
            None => Id::new().map_err(|_| Failure {
                name: "InternalError",
                message: "operation ID generation failed".into(),
                code: 1,
            })?,
        };
        Request::Call(CallRequest::from_value(json!({"call_id":call_id,"extension_key":key,"target":target,"operation":values[3],"params":params})).map_err(|_|invalid())?)
    };
    Ok(Parsed { url, ca, request })
}
#[cfg(test)]
mod tests;
