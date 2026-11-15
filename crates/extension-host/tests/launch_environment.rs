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
fn native_context_replaces_capabilities_and_preserves_user_variables() {
    use std::ffi::OsStr;
    let stale = [
        "SODACTL_URL",
        "SODACTL_TOKEN",
        "SODA_PANE_ID",
        "SODA_SERVER_URL",
        "SODA_AGENT_REPORT_SOCKET",
        "SODA_PANE_SOCKET",
        "SODA_SESSION",
        "SODA_HANDOFF_NONCE",
        "SODA_ACTIVE_WORKSPACE_ID",
        "SODA_ACTIVE_TAB_ID",
        "SODA_ACTIVE_PANE_ID",
        "SODA_ACTIVE_PANE_CWD",
        "SODA_COMMAND_ID",
        "SODA_EXTENSION_ID",
        "SODA_EXTENSION_SCOPE",
        "SODA_PROJECT_ROOT",
        "SODA_EXTENSION_RUN_ID",
    ];
    let mut base: Environment = stale
        .iter()
        .map(|k| ((*k).into(), "stale".into()))
        .collect();
    for (k, v) in [
        ("HOME", "/home/fixture"),
        ("LANG", "ja_JP.UTF-8"),
        ("API_KEY", "synthetic-user-value"),
        ("sodactl_token", "case-sensitive-custom"),
    ] {
        base.insert(k.into(), v.into());
    }
    let before = base.clone();
    let ctx = context();
    let env = build_environment(&base, &ctx).unwrap();
    for key in stale {
        assert_ne!(
            env.get(OsStr::new(key)).map(|v| v.as_os_str()),
            Some(OsStr::new("stale")),
            "{key}"
        );
    }
    for key in ["HOME", "LANG", "API_KEY", "sodactl_token"] {
        assert_eq!(env[OsStr::new(key)], base[OsStr::new(key)]);
    }
    assert_eq!(env[OsStr::new("SODA_EXTENSION_ID")], "test.extension");
    assert_eq!(env[OsStr::new("SODA_EXTENSION_SCOPE")], "project");
    assert_eq!(
        env[OsStr::new("SODA_EXTENSION_RUN_ID")],
        ctx.run_id.as_str()
    );
    assert_eq!(env[OsStr::new("SODA_PROJECT_ROOT")], "/project");
    assert!(!env.contains_key(OsStr::new("SODA_SERVER_URL")));
    assert!(!env.contains_key(OsStr::new("PATH")));
    assert_eq!(base, before);
    let mut ctx = ctx;
    ctx.scope = Scope::User;
    ctx.server_url = Some("http://127.0.0.1:4567".into());
    let env = build_environment(&base, &ctx).unwrap();
    assert!(!env.contains_key(OsStr::new("SODA_PROJECT_ROOT")));
    assert_eq!(env[OsStr::new("SODA_EXTENSION_SCOPE")], "user");
    assert_eq!(env[OsStr::new("SODA_SERVER_URL")], "http://127.0.0.1:4567");
    ctx.server_url = Some("".into());
    assert!(
        !build_environment(&base, &ctx)
            .unwrap()
            .contains_key(OsStr::new("SODA_SERVER_URL"))
    );
}
#[test]
fn project_path_selects_absolute_entries_and_user_path_is_literal() {
    use std::ffi::OsStr;
    for (input, expected) in [
        ("", "/usr/local/bin:/usr/bin:/bin"),
        (".:relative::", "/usr/local/bin:/usr/bin:/bin"),
        (":/a:relative:/b::/a/../b:/日本語", "/a:/b:/a/../b:/日本語"),
    ] {
        let base = Environment::from([("PATH".into(), input.into())]);
        let mut ctx = context();
        assert_eq!(
            build_environment(&base, &ctx).unwrap()[OsStr::new("PATH")],
            expected
        );
        ctx.scope = Scope::User;
        assert_eq!(
            build_environment(&base, &ctx).unwrap()[OsStr::new("PATH")],
            input
        );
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
