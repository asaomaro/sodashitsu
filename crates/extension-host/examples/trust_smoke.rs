//! Native trust model only. No files, authorization grants or child processes.
use serde_json::json;
use sodashitsu_extension_host::{
    registration::{Entry, Scope},
    trust::{Change, Document, Lookup, fingerprint, instance_key},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::current_dir()?;
    let root = root.to_str().ok_or("UTF8 fixture cwd required")?;
    let entry = Entry::from_value(
        json!({"id":"demo","execution":{"kind":"native","program":std::env::current_dir()?.join("not-executed")}}),
        Scope::Project,
    )?;
    let digest = fingerprint(Some(root), &entry)?;
    assert!(instance_key(Some(root), &entry)?.starts_with("project:"));
    let granted = Document::default().plan(Change::Approve {
        root,
        entry: &entry,
        expected: digest,
        at_ms: u64::MAX,
    })?;
    assert!(matches!(
        granted.lookup(root, entry.id(), digest),
        Lookup::Approved
    ));
    let denied = granted.plan(Change::Deny {
        root,
        id: entry.id(),
        digest,
        at_ms: 0,
    })?;
    assert!(matches!(
        denied.lookup(root, entry.id(), digest),
        Lookup::Denied
    ));
    let restored = Document::parse(denied.to_json()?.as_bytes())?;
    assert_eq!(restored, denied);
    let mut value = entry.to_value();
    value["description"] = json!("changed");
    let changed = Entry::from_value(value, Scope::Project)?;
    let next = fingerprint(Some(root), &changed)?;
    assert!(matches!(
        denied.lookup(root, entry.id(), next),
        Lookup::Pending {
            previous: Some(_),
            ..
        }
    ));
    assert_eq!(
        denied.plan(Change::RevokeApproved {
            root,
            id: entry.id()
        })?,
        denied
    );
    assert!(
        denied
            .plan(Change::Revoke {
                root,
                id: entry.id()
            })?
            .records()
            .is_empty()
    );
    assert!(Document::parse(br#"{"version":1,"records":[]}"#).is_err());
    println!(
        "native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)"
    );
    Ok(())
}
