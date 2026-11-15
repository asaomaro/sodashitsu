#![cfg(target_os = "linux")]
use sodashitsu_extension_host::launch::{Environment, PrepareError, Scope, resolve_node};
use std::{
    fs,
    os::unix::{
        ffi::OsStringExt,
        fs::{PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        // Same filesystem as the executable: hardlink coverage must not silently skip.
        let p = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(format!(
                "launch-node-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn executable(&self, name: &str) -> PathBuf {
        let p = self.0.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(
            &p,
            format!("#!/bin/sh\ntouch '{}'\n", self.0.join("executed").display()),
        )
        .unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p
    }
    fn env(&self, dirs: &[&Path]) -> Environment {
        [("PATH".into(), std::env::join_paths(dirs).unwrap())].into()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn explicit_priority_errors_and_no_execution() {
    let t = Temp::new();
    let a = t.executable("a/node");
    let b = t.executable("b/node");
    let env = t.env(&[b.parent().unwrap()]);
    assert_eq!(resolve_node(Some(&a), &env, Scope::User, &t.0).unwrap(), a);
    assert_eq!(resolve_node(None, &env, Scope::User, &t.0).unwrap(), b);
    assert_eq!(
        resolve_node(Some(&t.0.join("missing")), &env, Scope::User, &t.0),
        Err(PrepareError::InvalidNode)
    );
    assert_eq!(
        resolve_node(Some(Path::new("node")), &env, Scope::User, &t.0),
        Err(PrepareError::AbsolutePathRequired)
    );
    assert_eq!(
        resolve_node(None, &env, Scope::User, Path::new("relative")),
        Err(PrepareError::AbsolutePathRequired)
    );
    assert!(!t.0.join("executed").exists());
}
#[test]
fn path_order_skips_nonfiles_nonexec_and_missing() {
    let t = Temp::new();
    let a = t.executable("a/node");
    let b = t.executable("b/node");
    fs::create_dir_all(t.0.join("dir/node")).unwrap();
    let env = t.env(&[
        &t.0.join("missing"),
        &t.0.join("dir"),
        a.parent().unwrap(),
        b.parent().unwrap(),
    ]);
    assert_eq!(resolve_node(None, &env, Scope::Project, &t.0).unwrap(), a);
    fs::set_permissions(&a, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(resolve_node(None, &env, Scope::Project, &t.0).unwrap(), b);
    assert_eq!(
        resolve_node(None, &Environment::new(), Scope::User, &t.0),
        Err(PrepareError::NodeNotFound)
    );
    assert_eq!(
        resolve_node(
            None,
            &t.env(&[Path::new("/no/such/soda-node-dir")]),
            Scope::Project,
            &t.0
        ),
        Err(PrepareError::NodeNotFound)
    );
}
#[test]
fn relative_and_empty_user_path_use_explicit_cwd_project_drops_them() {
    let t = Temp::new();
    let cwd_node = t.executable("node");
    let relative = t.executable("relative/node");
    let system = t.executable("system/node");
    let env = t.env(&[Path::new("relative"), system.parent().unwrap()]);
    assert_eq!(
        resolve_node(None, &env, Scope::User, &t.0).unwrap(),
        relative
    );
    assert_eq!(
        resolve_node(None, &env, Scope::Project, &t.0).unwrap(),
        system
    );
    let env = t.env(&[Path::new(""), system.parent().unwrap()]);
    assert_eq!(
        resolve_node(None, &env, Scope::User, &t.0).unwrap(),
        cwd_node
    );
    assert_eq!(
        resolve_node(None, &env, Scope::Project, &t.0).unwrap(),
        system
    );
}
#[test]
fn excludes_self_via_symlink_and_hardlink_and_path_continues() {
    let t = Temp::new();
    let own = std::env::current_exe().unwrap();
    fs::create_dir(t.0.join("self")).unwrap();
    let link = t.0.join("self/node");
    symlink(&own, &link).unwrap();
    let hard = t.0.join("hard-node");
    fs::hard_link(&own, &hard).unwrap();
    for p in [&own, &link, &hard] {
        assert_eq!(
            resolve_node(Some(p), &Environment::new(), Scope::User, &t.0),
            Err(PrepareError::NodeIsSelf)
        );
    }
    let valid = t.executable("valid/node");
    let env = t.env(&[link.parent().unwrap(), valid.parent().unwrap()]);
    assert_eq!(resolve_node(None, &env, Scope::User, &t.0).unwrap(), valid);
    assert!(!t.0.join("executed").exists());
}
#[test]
fn node_in_non_utf8_directory() {
    let t = Temp::new();
    let dir = t.0.join(std::ffi::OsString::from_vec(b"raw\xff".to_vec()));
    fs::create_dir(&dir).unwrap();
    let node = dir.join("node");
    fs::write(&node, b"not executed").unwrap();
    fs::set_permissions(&node, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        resolve_node(None, &t.env(&[&dir]), Scope::Project, &t.0).unwrap(),
        node
    );
}
#[cfg(feature = "process")]
#[test]
fn adapters_preserve_explicit_argv() {
    use sodashitsu_extension_host::launch::{Context, prepare_javascript, prepare_native};
    use std::ffi::OsStr;
    let t = Temp::new();
    let node = t.executable("bin/node");
    let env = t.env(&[node.parent().unwrap()]);
    let ctx = Context {
        id: "fixture".into(),
        scope: Scope::Project,
        root: Some(t.0.clone()),
        run_id: "00000000-0000-4000-8000-000000000001".into(),
        server_url: None,
    };
    let raw = std::ffi::OsString::from_vec(b"raw\xff ; $(literal)".to_vec());
    let script = t.0.join("script with spaces.mjs");
    let js = prepare_javascript(&script, vec![raw.clone()], &t.0, &env, &ctx, None).unwrap();
    assert_eq!(js.program, node);
    assert_eq!(js.args, vec![script.into_os_string(), raw.clone()]);
    let native = prepare_native(Path::new("/native"), vec![raw.clone()], &t.0, &env, &ctx).unwrap();
    assert_eq!(native.args, vec![raw]);
    let command = OsStr::new("printf '%s' \"quoted $VARIABLE\" | cat");
    let shell = prepare_native(
        Path::new("/bin/sh"),
        vec!["-c".into(), command.into()],
        &t.0,
        &env,
        &ctx,
    )
    .unwrap();
    assert_eq!(shell.program, Path::new("/bin/sh"));
    assert_eq!(shell.args, vec![OsStr::new("-c"), command]);
    assert!(matches!(
        prepare_native(Path::new("relative"), vec![], &t.0, &env, &ctx),
        Err(PrepareError::AbsolutePathRequired)
    ));
    assert!(matches!(
        prepare_javascript(Path::new("relative"), vec![], &t.0, &env, &ctx, None),
        Err(PrepareError::AbsolutePathRequired)
    ));
}
