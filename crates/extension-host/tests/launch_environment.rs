#![cfg(target_os = "linux")]
use sodashitsu_extension_host::launch::{Context, Environment, Scope, build_environment};
use std::{
    ffi::OsString,
    os::unix::ffi::{OsStrExt, OsStringExt},
};

fn context() -> Context {
    Context {
        id: "test.extension".into(),
        scope: Scope::Project,
        root: Some("/project".into()),
        run_id: "00000000-0000-4000-8000-000000000001".into(),
        server_url: None,
    }
}
#[test]
fn old_posix_environment_oracle() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/extensions/launch-environment.json"
    ))
    .unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 72);
    for (i, case) in cases.iter().enumerate() {
        let convert = |v: &serde_json::Value| -> Environment {
            v.as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.into(), v.as_str().unwrap().into()))
                .collect()
        };
        let base = convert(&case["base"]);
        let before = base.clone();
        let c = &case["context"];
        let ctx = Context {
            id: c["id"].as_str().unwrap().into(),
            scope: if c["scope"] == "project" {
                Scope::Project
            } else {
                Scope::User
            },
            root: c["root"].as_str().map(Into::into),
            run_id: c["runId"].as_str().unwrap().into(),
            server_url: case["serverUrl"].as_str().map(Into::into),
        };
        assert_eq!(
            build_environment(&base, &ctx).unwrap(),
            convert(&case["expected"]),
            "case {i}"
        );
        assert_eq!(base, before);
    }
}
#[test]
fn raw_os_values_and_path_are_preserved() {
    let mut base = Environment::new();
    base.insert(
        OsString::from_vec(b"CUSTOM_\xff".to_vec()),
        OsString::from_vec(b"value\xfe".to_vec()),
    );
    base.insert(
        "PATH".into(),
        OsString::from_vec(b":relative:/a\xff:/b/../c".to_vec()),
    );
    let before = base.clone();
    let mut ctx = context();
    ctx.root = Some(std::path::PathBuf::from(OsString::from_vec(
        b"/root\xfe".to_vec(),
    )));
    let env = build_environment(&base, &ctx).unwrap();
    assert_eq!(
        env[&OsString::from_vec(b"CUSTOM_\xff".to_vec())].as_bytes(),
        b"value\xfe"
    );
    assert_eq!(
        env[std::ffi::OsStr::new("PATH")].as_bytes(),
        b"/a\xff:/b/../c"
    );
    assert_eq!(
        env[std::ffi::OsStr::new("SODA_PROJECT_ROOT")].as_bytes(),
        b"/root\xfe"
    );
    ctx.scope = Scope::User;
    assert_eq!(
        build_environment(&base, &ctx).unwrap()[std::ffi::OsStr::new("PATH")],
        base[std::ffi::OsStr::new("PATH")]
    );
    assert_eq!(base, before);
}
