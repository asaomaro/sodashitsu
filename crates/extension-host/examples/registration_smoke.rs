//! Production native registration model only; no files, child processes or grants.
use serde_json::json;
use sodashitsu_extension_host::registration::{Document, Entry, Error, Execution, Scope};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::current_dir()?.join("fixture-not-executed");
    let value = json!({"schema_version":1,"extensions":[{"id":"native","execution":{"kind":"native","program":path,"args":["literal $(argument); space"]},"allow":["desktop-agent","agent-start"],"main_view":{"title":"主画面","display":"main"},"views":[{"id":"info","title":"情報","placements":["right"],"terminal":"markdown"}]},{"id":"javascript","execution":{"kind":"javascript","script":path}}]});
    let document = Document::parse(value.to_string().as_bytes(), Scope::User)?;
    assert_eq!(document.entries().len(), 2);
    assert!(matches!(
        document.entries()[0].execution(),
        Execution::Native { .. }
    ));
    assert!(matches!(
        document.entries()[1].execution(),
        Execution::Javascript { .. }
    ));
    assert_eq!(document.entries()[0].main_view().unwrap().title, "主画面");
    assert_eq!(document.entries()[0].views().len(), 1);
    let canonical = document.to_json()?;
    assert_eq!(
        Document::parse(canonical.as_bytes(), Scope::User)?,
        document
    );
    assert!(Entry::from_value(json!({"id":"old","command":"old"}), Scope::User).is_err());
    let mut project = document.entries()[0].to_value();
    project["cwd"] = json!(std::env::current_dir()?);
    assert_eq!(
        Entry::from_value(project, Scope::Project).unwrap_err(),
        Error::Scope
    );
    assert!(Document::parse(br#"{"schema_version":2,"extensions":[]}"#, Scope::User).is_err());
    println!(
        "native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)"
    );
    Ok(())
}
