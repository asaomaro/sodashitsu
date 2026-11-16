#![cfg(feature = "registration")]
use serde_json::{Value, json};
use sodashitsu_extension_host::registration::{Entry, Error, PackageRef, Scope};
const ID: &str = "12345678-1234-4234-8234-123456789abc";
fn entry() -> Entry {
    Entry::from_value(json!({"id":"managed","execution":{"kind":"javascript","script":"/private/payload/entry.mjs","args":["literal"]},"allow":["script-html"],"description":"private text"}), Scope::User).unwrap()
}
fn managed() -> Entry {
    let entry = entry();
    let reference = PackageRef::new(
        ID,
        &"a".repeat(64),
        &entry.package_binding_digest().unwrap(),
    )
    .unwrap();
    entry.with_package(reference).unwrap()
}
#[test]
fn current_unmanaged_remains_unmanaged_and_managed_roundtrips() {
    let plain = entry();
    assert!(plain.package().is_none());
    assert!(plain.to_value().get("package").is_none());
    assert!(!plain.package_binding_matches().unwrap());
    let managed = managed();
    assert_eq!(
        Entry::parse(managed.to_json().unwrap().as_bytes(), Scope::User).unwrap(),
        managed
    );
    let reference = managed.package().unwrap();
    assert_eq!(reference.install_id(), ID);
    assert_eq!(reference.digest(), "a".repeat(64));
    assert_eq!(
        reference.registration_digest(),
        plain.package_binding_digest().unwrap()
    );
    assert!(!format!("{reference:?}").contains(ID));
    assert!(managed.package_binding_matches().unwrap());
}
#[test]
fn package_reference_rejects_unknown_fields_versions_and_noncanonical_ids_or_hashes() {
    let value = managed().to_value();
    for (key, invalid) in [
        ("storage_version", json!(2)),
        ("storage_version", Value::Null),
        ("install_id", json!("00000000-0000-0000-0000-000000000000")),
        ("install_id", json!(ID.to_uppercase())),
        ("install_id", json!(ID.replace('-', ""))),
        ("install_id", json!("../escape")),
        ("digest", json!("A".repeat(64))),
        ("digest", json!("g".repeat(64))),
        ("digest", json!("a".repeat(63))),
        ("registration_digest", json!("x")),
    ] {
        let mut invalid_value = value.clone();
        invalid_value["package"][key] = invalid;
        assert!(
            Entry::from_value(invalid_value, Scope::User).is_err(),
            "{key}"
        );
    }
    let mut unknown = value.clone();
    unknown["package"]["legacy"] = json!(true);
    assert_eq!(
        Entry::from_value(unknown, Scope::User).unwrap_err(),
        Error::Shape
    );
    let mut missing = value;
    missing["package"].as_object_mut().unwrap().remove("digest");
    assert_eq!(
        Entry::from_value(missing, Scope::User).unwrap_err(),
        Error::Shape
    );
}
#[test]
fn binding_ignores_enabled_and_package_reference_but_covers_current_registration() {
    let original = managed();
    let digest = original.package_binding_digest().unwrap();
    for enabled in [false, true] {
        let entry = original.with_enabled(enabled).unwrap();
        assert_eq!(entry.enabled(), enabled);
        assert_eq!(entry.package_binding_digest().unwrap(), digest);
        assert!(entry.package_binding_matches().unwrap());
    }
    for (field, replacement) in [
        ("id", json!("another")),
        ("description", json!("changed")),
        ("allow", json!([])),
        ("cwd", json!("/elsewhere")),
        (
            "execution",
            json!({"kind":"javascript","script":"/elsewhere/entry.mjs","args":["literal"]}),
        ),
        ("on_unresponsive", json!("block")),
    ] {
        let mut value = original.to_value();
        value[field] = replacement;
        let changed = Entry::from_value(value, Scope::User).unwrap();
        assert_ne!(changed.package_binding_digest().unwrap(), digest, "{field}");
        assert!(!changed.package_binding_matches().unwrap(), "{field}");
    }
    let mut value = original.to_value();
    value["package"]["digest"] = json!("b".repeat(64));
    let changed = Entry::from_value(value, Scope::User).unwrap();
    assert_eq!(changed.package_binding_digest().unwrap(), digest);
}
#[test]
fn enabled_change_revalidates_the_exact_canonical_byte_limit() {
    use sodashitsu_extension_host::registration::{ARG_BYTES, FILE_BYTES};
    let mut value = entry().to_value();
    value["execution"]["args"] = json!(["\u{1}".repeat(ARG_BYTES), "x".repeat(ARG_BYTES), ""]);
    let base = Entry::from_value(value.clone(), Scope::User).unwrap();
    let remaining = FILE_BYTES - base.to_json().unwrap().len();
    assert!(remaining <= ARG_BYTES);
    value["execution"]["args"][2] = json!("x".repeat(remaining));
    let exact = Entry::from_value(value, Scope::User).unwrap();
    assert_eq!(exact.to_json().unwrap().len(), FILE_BYTES);
    assert!(exact.with_enabled(true).is_ok());
    // false takes one more byte than true. Never return an invalid Entry.
    assert_eq!(exact.with_enabled(false).unwrap_err(), Error::Limit);
}
