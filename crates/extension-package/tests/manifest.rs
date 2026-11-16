use serde_json::{Value, json};
use sodashitsu_extension_host::registration::{Execution, Scope};
use sodashitsu_extension_package::{Error, MANIFEST_BYTES, Manifest, NativeArch, NativeOs};
use std::path::Path;

fn base() -> Value {
    json!({"schema_version":1,"id":"observer","version":"1.0.0","name":"観察😀","description":"現在package","execution":{"kind":"javascript","entry":"extension.mjs"},"files":[{"path":"extension.mjs","executable":false}]})
}
fn parse(value: Value) -> Result<Manifest, Error> {
    Manifest::parse(value.to_string().as_bytes())
}
fn root() -> &'static Path {
    Path::new(if cfg!(windows) {
        r"C:\installed"
    } else {
        "/installed"
    })
}

#[test]
fn current_manifest_defaults_roundtrip_and_redacted_debug() {
    let manifest = parse(base()).unwrap();
    assert_eq!(manifest.id(), "observer");
    assert_eq!(manifest.name(), "観察😀");
    assert_eq!(manifest.kind(), "javascript");
    assert_eq!(manifest.entry(), "extension.mjs");
    assert_eq!(manifest.target(), None);
    assert!(!manifest.files()[0].executable());
    let value = manifest.as_value();
    assert_eq!(value["execution"]["args"], json!([]));
    assert_eq!(value["allow"], json!([]));
    assert_eq!(value["on_unresponsive"], "pass");
    assert_eq!(parse(value.clone()).unwrap(), manifest);
    assert_eq!(serde_json::to_value(&manifest).unwrap(), value);
    assert!(!format!("{manifest:?}").contains("観察"));
}
#[test]
fn binding_is_always_disabled_and_preserves_current_fields_and_scope() {
    let mut value = base();
    value["execution"]["args"] = json!(["hello", "日本語"]);
    value["allow"] = json!(["desktop-agent", "script-html", "agent-start"]);
    value["main_view"] = json!({"title":"Main","display":"main","mobile_display":"phone","terminal_display":"term","requires_project":true});
    value["views"] = json!([{"id":"side","title":"Side","placements":["left","float"],"targets":["pane"],"assistant":true,"requires_project":true,"terminal":"markdown"}]);
    value["on_unresponsive"] = json!("block");
    let manifest = parse(value).unwrap();
    for scope in [Scope::User, Scope::Project] {
        let entry = manifest.bind(root(), scope, "linux", "aarch64").unwrap();
        assert!(!entry.enabled());
        assert_eq!(entry.scope(), scope);
        assert_eq!(entry.cwd(), None);
        let current = entry.to_value();
        assert_eq!(
            current["execution"]["script"],
            root().join("extension.mjs").to_str().unwrap()
        );
        assert!(current["execution"]["node"].is_null());
        assert_eq!(current["execution"]["args"], json!(["hello", "日本語"]));
        assert_eq!(current["description"], "現在package");
        assert_eq!(current["main_view"]["mobile_display"], "phone");
        assert_eq!(current["views"][0]["terminal"], "markdown");
        assert_eq!(
            current["allow"],
            json!(["agent-start", "desktop-agent", "script-html"])
        );
        assert_eq!(current["on_unresponsive"], "block");
    }
    assert_eq!(
        manifest
            .bind(Path::new("relative"), Scope::User, "linux", "x86_64")
            .unwrap_err(),
        Error::Path
    );
}
#[test]
fn native_target_requires_executable_entry_and_exact_matching_binding() {
    for os in ["linux", "macos", "windows"] {
        for arch in ["x86_64", "aarch64"] {
            let mut value = base();
            value["execution"] =
                json!({"kind":"native","entry":"bin/observer","target":{"os":os,"arch":arch}});
            value["files"] = json!([{"path":"bin/observer","executable":true}]);
            let manifest = parse(value.clone()).unwrap();
            assert!(matches!(
                manifest
                    .bind(root(), Scope::User, os, arch)
                    .unwrap()
                    .execution(),
                Execution::Native { .. }
            ));
            assert_eq!(
                manifest
                    .bind(root(), Scope::User, "other", arch)
                    .unwrap_err(),
                Error::UnsupportedTarget
            );
            assert_eq!(
                manifest.bind(root(), Scope::User, os, "other").unwrap_err(),
                Error::UnsupportedTarget
            );
            value["files"][0]["executable"] = json!(false);
            assert_eq!(parse(value).unwrap_err(), Error::Value);
        }
    }
    assert_eq!(NativeOs::Macos.as_str(), "macos");
    assert_eq!(NativeArch::X86_64.as_str(), "x86_64");
}
#[test]
fn unknown_versions_fields_invalid_unicode_json_and_duplicate_keys_are_rejected() {
    let mut value = base();
    value["schema_version"] = json!(2);
    assert_eq!(parse(value).unwrap_err(), Error::Version);
    for field in ["extra", "schemaVersion", "enabled", "cwd"] {
        let mut value = base();
        value[field] = json!(true);
        assert_eq!(parse(value).unwrap_err(), Error::Shape);
    }
    let source = base().to_string();
    let duplicate = source.replacen("{", "{\"id\":\"other\",", 1);
    for bytes in [
        duplicate.into_bytes(),
        vec![255],
        b"\xef\xbb\xbf{}".to_vec(),
        br#"{"name":"\ud800"}"#.to_vec(),
    ] {
        assert!(Manifest::parse(&bytes).is_err());
    }
    assert!(Manifest::parse(&vec![b' '; MANIFEST_BYTES + 1]).is_err());
    let mut exact = vec![b' '; MANIFEST_BYTES - source.len()];
    exact.extend_from_slice(source.as_bytes());
    assert!(Manifest::parse(&exact).is_ok());
    let nodes = format!("[{}0]", "0,".repeat(8192));
    assert_eq!(Manifest::parse(nodes.as_bytes()).unwrap_err(), Error::Limit);
    let nested = format!("{}0{}", "[".repeat(14), "]".repeat(14));
    assert_eq!(
        Manifest::parse(nested.as_bytes()).unwrap_err(),
        Error::Limit
    );
}
#[test]
fn portable_paths_reject_escape_reserved_names_depth_and_file_prefix_collisions() {
    for path in [
        "/escape.mjs",
        "../escape.mjs",
        "a/../escape.mjs",
        "a//b.mjs",
        "./entry.mjs",
        "a\\b.mjs",
        "C:entry.mjs",
        "con.mjs",
        "bin/COM1.exe",
        "NUL/x.mjs",
        "a./b.mjs",
        "a b.mjs",
        "日本語.mjs",
        "a/b/c/d/e/f/g/h/i.mjs",
    ] {
        let mut value = base();
        value["execution"]["entry"] = json!(path);
        value["files"][0]["path"] = json!(path);
        assert!(parse(value).is_err(), "{path}");
    }
    for files in [
        json!([{"path":"extension.mjs","executable":false},{"path":"soda-plugin.json","executable":false}]),
        json!([{"path":"extension.mjs","executable":false},{"path":"asset","executable":false},{"path":"asset/nested","executable":false}]),
    ] {
        let mut value = base();
        value["files"] = files;
        assert_eq!(parse(value).unwrap_err(), Error::Path);
    }
    let mut value = base();
    value["files"][0]["path"] = json!("different.mjs");
    assert_eq!(parse(value).unwrap_err(), Error::Path);
}
#[test]
fn casefold_duplicates_and_casefold_file_ancestors_are_rejected() {
    for names in [
        ["extension.mjs", "EXTENSION.MJS"],
        ["Asset", "asset/nested"],
    ] {
        let mut value = base();
        let mut files = vec![
            json!({"path":names[0],"executable":false}),
            json!({"path":names[1],"executable":false}),
        ];
        if names[0] != "extension.mjs" {
            files.push(json!({"path":"extension.mjs","executable":false}));
        }
        value["files"] = json!(files);
        assert_eq!(parse(value).unwrap_err(), Error::Path);
    }
}
#[test]
fn metadata_versions_file_count_and_current_registration_limits_are_enforced() {
    for version in [
        "01.0.0",
        "1.0",
        "1.0.0.0",
        "1.0.-1",
        "4294967296.0.0",
        "1.0.0\n",
    ] {
        let mut value = base();
        value["version"] = json!(version);
        assert_eq!(parse(value).unwrap_err(), Error::Value);
    }
    let mut value = base();
    value["version"] = json!("4294967295.0.0");
    assert!(parse(value).is_ok());
    for (field, bad) in [
        ("name", json!("")),
        ("description", json!("bad\ntext")),
        ("id", json!("UPPER")),
        ("allow", json!(["agent-start", "agent-start"])),
        ("allow", json!(["unknown"])),
    ] {
        let mut value = base();
        value[field] = bad;
        assert!(parse(value).is_err());
    }
    let mut value = base();
    value["name"] = json!("😀".repeat(80));
    assert!(parse(value.clone()).is_ok());
    value["name"] = json!("😀".repeat(81));
    assert_eq!(parse(value).unwrap_err(), Error::Limit);
    let mut value = base();
    value["files"] = json!([]);
    assert_eq!(parse(value).unwrap_err(), Error::Limit);
    let mut value = base();
    let mut files = vec![json!({"path":"extension.mjs","executable":false})];
    for index in 0..127 {
        files.push(json!({"path":format!("file-{index}"),"executable":false}));
    }
    value["files"] = json!(files);
    assert_eq!(parse(value.clone()).unwrap().files().len(), 128);
    value["files"]
        .as_array_mut()
        .unwrap()
        .push(json!({"path":"too-many","executable":false}));
    assert_eq!(parse(value).unwrap_err(), Error::Limit);
    let mut value = base();
    value["execution"]["args"] = json!(vec!["x"; 65]);
    assert_eq!(parse(value).unwrap_err(), Error::Limit);
    let mut value = base();
    value["main_view"] = json!({"title":"Title","display":"invalid/name"});
    assert!(parse(value).is_err());
}
