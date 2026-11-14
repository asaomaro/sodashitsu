//! Isolated controller/real-process exercise; no production service adapter.
#[cfg(target_os = "linux")]
mod linux {
    use sodashitsu_extension_host::{
        controller::{
            Controller, Error, Options,
            actions::WriteProgress,
            model::{Decision, Pane, RunState, SessionSnapshot, Workspace},
            ports::{BusinessError, Features, HandlerFuture, NoServices, Ports, RunContext},
            runtime::{Executable, LaunchResolver},
        },
        launch::PrepareError,
    };
    use sodashitsu_protocol::json_values::{Limits, normalize_text};
    use std::{
        os::unix::fs::{DirBuilderExt, PermissionsExt},
        path::PathBuf,
        sync::Arc,
        time::Duration,
    };
    use tokio::time::{sleep, timeout};
    struct RuntimeSelection {
        native: PathBuf,
        node: PathBuf,
        script: PathBuf,
    }
    impl LaunchResolver for RuntimeSelection {
        fn select(
            &self,
            d: &sodashitsu_extension_host::controller::reconcile::Desired,
        ) -> Result<Executable, PrepareError> {
            Ok(if d.entry.entry().id == "native" {
                Executable::Native {
                    program: self.native.clone(),
                    args: vec!["controller".into()],
                }
            } else {
                Executable::Javascript {
                    script: self.script.clone(),
                    args: vec![],
                    node: Some(self.node.clone()),
                }
            })
        }
    }
    struct Screen(NoServices);
    impl Ports for Screen {
        fn features(&self, c: &RunContext) -> Result<Features, BusinessError> {
            self.0.features(c)
        }
        fn handle<'a>(
            &'a self,
            c: &'a RunContext,
            r: &'a sodashitsu_extension_host::request::Request<'a>,
        ) -> HandlerFuture<'a> {
            self.0.handle(c, r)
        }
        fn is_screen(&self, client: &str) -> bool {
            client == "screen"
        }
    }
    async fn ready(c: &Controller, key: &str) {
        timeout(Duration::from_secs(5), async {
            loop {
                let log = c.log(key).unwrap();
                if log
                    .lines
                    .iter()
                    .any(|line| String::from_utf16_lossy(line).contains("controller peer verified"))
                {
                    break;
                }
                assert!(
                    c.snapshot()
                        .iter()
                        .any(|v| v.key == key && v.state == RunState::Running),
                    "peer stopped before completing protocol"
                );
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
    }
    async fn refresh(c: &Controller) {
        timeout(Duration::from_secs(5), async {
            loop {
                match c.reload().await {
                    Ok(()) => break,
                    Err(Error::Busy) => tokio::task::yield_now().await,
                    other => panic!("reload: {other:?}"),
                }
            }
        })
        .await
        .unwrap();
    }
    pub async fn run() {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        assert_eq!(args.len(), 4);
        let root = PathBuf::from(&args[1]);
        for folder in ["state", "session", "project"] {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(root.join(folder))
                .unwrap();
        }
        let config = root.join("state/extensions.json");
        std::fs::write(&config, r#"{"extensions":[{"id":"native","command":"explicit-native-fixture"},{"id":"node","command":"explicit-node-fixture"}]}"#).unwrap();
        std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut options = Options::new(root.join("state"), root.join("session"), root.clone());
        options.resolver = Arc::new(RuntimeSelection {
            native: args[0].clone().into(),
            node: args[2].clone().into(),
            script: args[3].clone().into(),
        });
        let c =
            Controller::with_ports(options, Arc::new(Screen(NoServices::new().unwrap()))).unwrap();
        const WS: &str = "00000000-0000-4000-8000-000000000001";
        const PANE: &str = "00000000-0000-4000-8000-000000000002";
        c.publish_snapshot(SessionSnapshot {
            workspaces: vec![Workspace {
                id: WS.into(),
                cwd: root.join("project").to_str().unwrap().into(),
                project_dir: Some(root.join("project").to_str().unwrap().into()),
            }],
            panes: vec![Pane {
                id: PANE.into(),
                workspace_id: WS.into(),
                wire: normalize_text(
                    &format!(r#"{{"id":"{PANE}","workspaceId":"{WS}"}}"#),
                    Limits::outbound(),
                )
                .unwrap(),
            }],
        })
        .unwrap();
        c.start().await.unwrap();
        ready(&c, "user:native").await;
        ready(&c, "user:node").await;
        let original = c.snapshot();
        assert_eq!(original.len(), 2);
        assert_ne!(original[0].run_id, original[1].run_id);
        assert!(matches!(
            c.set_enabled("agent", "user:node", false),
            Err(Error::ScreenRequired)
        ));
        let native_before = original
            .iter()
            .find(|v| v.key == "user:native")
            .unwrap()
            .run_id
            .clone();
        timeout(Duration::from_secs(5), async {
            loop {
                match c.restart("user:native").await {
                    Ok(()) => break,
                    Err(Error::Busy) => tokio::task::yield_now().await,
                    other => panic!("restart: {other:?}"),
                }
            }
        })
        .await
        .unwrap();
        ready(&c, "user:native").await;
        assert_ne!(
            c.snapshot()
                .iter()
                .find(|v| v.key == "user:native")
                .unwrap()
                .run_id,
            native_before
        );
        let ticket = timeout(Duration::from_secs(5), async {
            loop {
                match c.set_enabled("screen", "user:node", false) {
                    Ok(t) => break t,
                    Err(Error::Busy) => tokio::task::yield_now().await,
                    other => panic!("disable: {other:?}"),
                }
            }
        })
        .await
        .unwrap();
        assert!(matches!(
            ticket.wait().await,
            WriteProgress::Finished(Ok(_))
        ));
        refresh(&c).await;
        assert_eq!(
            c.snapshot()
                .iter()
                .find(|v| v.key == "user:node")
                .unwrap()
                .decision,
            Decision::Disabled
        );
        let saved: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(root.join("state/extension-state.json")).unwrap(),
        )
        .unwrap();
        assert!(saved.to_string().contains("user:node"));
        let report = c.stop().await;
        assert!(report.complete);
        assert!(report.write.is_none());
        assert!(report.reports.iter().all(|r| r.leader_reaped));
        println!(
            "controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed"
        );
    }
}
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    linux::run().await
}
#[cfg(not(target_os = "linux"))]
fn main() {
    panic!("controller smoke requires Linux")
}
