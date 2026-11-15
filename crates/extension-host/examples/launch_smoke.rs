#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    use sodashitsu_extension_host::{
        launch::{Context, Environment, Scope, prepare_javascript, prepare_native},
        lines::LineItem,
        process::{Cause, spawn},
    };
    use std::{ffi::OsStr, path::PathBuf};
    use tokio::time::{Duration, timeout};
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    assert_eq!(args.len(), 4, "launch_smoke FIXTURE CWD NODE SCRIPT");
    let native = PathBuf::from(&args[0]);
    let cwd = PathBuf::from(&args[1]);
    let node = PathBuf::from(&args[2]);
    let script = PathBuf::from(&args[3]);
    // Synthetic input only: never capture or print the ambient server environment.
    let mut base = Environment::new();
    for key in [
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
    ] {
        base.insert(key.into(), "synthetic-stale".into());
    }
    base.insert("API_KEY".into(), "synthetic-custom".into());
    base.insert(
        "PATH".into(),
        std::env::join_paths([std::path::Path::new("relative"), node.parent().unwrap()]).unwrap(),
    );
    let ctx = Context {
        id: "fixture.extension".into(),
        scope: Scope::Project,
        root: Some(cwd.clone()),
        run_id: "00000000-0000-4000-8000-000000000001".into(),
        server_url: Some("http://127.0.0.1:4000".into()),
    };
    let arg = "space ; $(literal) 操舵室";
    let specs = [
        prepare_native(
            &native,
            vec!["environment".into(), arg.into()],
            &cwd,
            &base,
            &ctx,
        )
        .unwrap(),
        prepare_javascript(&script, vec![arg.into()], &cwd, &base, &ctx, None).unwrap(),
    ];
    for spec in specs {
        let mut child = spawn(spec).await.unwrap();
        let mut out = child.take_stdout().unwrap();
        let mut err = child.take_stderr().unwrap();
        let ready = timeout(Duration::from_secs(2), out.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(ready.item(),LineItem::Line{text,..} if text.contains("\"ready\"")));
        drop(ready);
        let checked = timeout(Duration::from_secs(2), out.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(checked.item(),LineItem::Line{text,..} if text=="{\"envOk\":true}"));
        drop(checked);
        let mut diagnostic = Vec::new();
        while !diagnostic.ends_with(b"\n") {
            let p = timeout(Duration::from_secs(2), err.recv())
                .await
                .unwrap()
                .unwrap();
            diagnostic.extend_from_slice(p.bytes());
            assert!(diagnostic.len() <= 4096);
        }
        assert_eq!(diagnostic, b"fixture diagnostic\n");
        child.try_send_line("{\"echo\":\"操舵室\"}").unwrap();
        let echo = timeout(Duration::from_secs(2), out.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(echo.item(),LineItem::Line{text,..} if text=="{\"echo\":\"操舵室\"}"));
        drop(echo);
        child.close_stdin();
        let report = timeout(Duration::from_secs(4), child.wait()).await.unwrap();
        assert_eq!(report.cause, Cause::Exited);
        assert_eq!(report.code, Some(0));
        assert!(report.leader_reaped);
        assert!(!report.timed_out);
        assert!(!report.group_signal_error);
    }
    let spec=prepare_native(std::path::Path::new("/bin/sh"),vec!["-c".into(),OsStr::new("test -z \"${SODACTL_TOKEN+x}\" && test \"$SODA_EXTENSION_ID\" = fixture.extension && printf '%s\\n' '{\"explicit_shell\":true}'").into()],&cwd,&base,&ctx).unwrap();
    let mut child = spawn(spec).await.unwrap();
    let mut out = child.take_stdout().unwrap();
    child.close_stdin();
    let packet = timeout(Duration::from_secs(2), out.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(packet.item(),LineItem::Line{text,..} if text=="{\"explicit_shell\":true}"));
    drop(packet);
    let report = timeout(Duration::from_secs(4), child.wait()).await.unwrap();
    assert_eq!(report.code, Some(0));
    assert_eq!(report.cause, Cause::Exited);
    assert!(!report.timed_out);
    println!(
        "launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed"
    );
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("launch smoke: unsupported platform");
    std::process::exit(2);
}
