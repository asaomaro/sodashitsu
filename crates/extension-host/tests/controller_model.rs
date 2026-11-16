#![cfg(feature = "controller")]
use serde_json::{Value, json};
use sodashitsu_extension_host::{
    controller::model::*,
    registration::{Allow, Scope},
    trust::Digest,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, mpsc},
};
const WS: &str = "00000000-0000-4000-8000-000000000001";
const PANE: &str = "00000000-0000-4000-8000-000000000002";
fn snapshot(path: &str) -> SessionSnapshot {
    SessionSnapshot {
        workspaces: vec![Workspace {
            id: WS.into(),
            cwd: path.into(),
            project_dir: None,
        }],
        panes: vec![Pane {
            id: PANE.into(),
            workspace_id: WS.into(),
            value: json!({"id":PANE,"workspaceId":WS,"agent":null}),
        }],
    }
}
fn digest() -> Digest {
    Digest::from_hex(&"0".repeat(64)).unwrap()
}

#[test]
fn pane_binding_checks_exact_workspace_and_allow_before_callback() {
    let r = Registry::new();
    let initial = snapshot("/project");
    let expected = initial.workspaces[0].clone();
    r.publish(initial).unwrap();
    let epoch = r.begin().unwrap();
    let a = r
        .register(
            epoch,
            "user:fixture".into(),
            RunId::new().unwrap(),
            Scope::User,
            None,
            vec![Allow::ScriptHtml],
        )
        .unwrap();
    assert_eq!(
        a.with_pane_binding(PANE, &expected, Some(Allow::ScriptHtml), || 42),
        Ok(42)
    );
    for wrong in [
        Workspace {
            id: RunId::new().unwrap().as_str().into(),
            ..expected.clone()
        },
        Workspace {
            cwd: "/changed".into(),
            ..expected.clone()
        },
        Workspace {
            project_dir: Some("/project".into()),
            ..expected.clone()
        },
    ] {
        assert_eq!(
            a.with_pane_binding(PANE, &wrong, None, || panic!("stale binding")),
            Err(ModelError::Stale)
        );
    }
    assert_eq!(
        a.with_pane_binding(PANE, &expected, Some(Allow::AgentStart), || panic!(
            "missing allow"
        )),
        Err(ModelError::OutOfScope)
    );
    assert_eq!(
        a.with_pane_binding(
            "00000000-0000-4000-8000-000000000099",
            &expected,
            None,
            || panic!("missing pane")
        ),
        Err(ModelError::OutOfScope)
    );
    r.publish(snapshot("/changed")).unwrap();
    assert_eq!(
        a.with_pane_binding(PANE, &expected, None, || panic!("changed workspace")),
        Err(ModelError::Stale)
    );
    let current = r.snapshot().workspaces[0].clone();
    assert!(a.with_pane_binding(PANE, &current, None, || ()).is_ok());
    r.stop();
    assert!(
        a.with_pane_binding(PANE, &current, None, || panic!("stopped"))
            .is_err()
    );
}

#[test]
fn pane_binding_cannot_bypass_project_root_or_revoked_run() {
    let r = Registry::new();
    r.publish(snapshot("/project")).unwrap();
    let epoch = r.begin().unwrap();
    let expected = r.snapshot().workspaces[0].clone();
    r.publish_roots(
        epoch,
        BTreeMap::from([(
            WS.into(),
            RootBinding {
                folder: expected.folder(),
                root: Some("/root".into()),
            },
        )]),
    )
    .unwrap();
    let run = RunId::new().unwrap();
    let a = r
        .register(
            epoch,
            "project:fixture".into(),
            run.clone(),
            Scope::Project,
            Some("/root".into()),
            vec![],
        )
        .unwrap();
    assert!(a.with_pane_binding(PANE, &expected, None, || ()).is_ok());
    r.publish_roots(epoch, BTreeMap::new()).unwrap();
    assert_eq!(
        a.with_pane_binding(PANE, &expected, None, || panic!("root revoked")),
        Err(ModelError::OutOfScope)
    );
    assert!(r.revoke("project:fixture", &run));
    assert_eq!(
        a.with_pane_binding(PANE, &expected, None, || panic!("run revoked")),
        Err(ModelError::Stale)
    );
}
#[test]
fn native_exit_backoff_retry_and_success_transitions() {
    let mut state = Status::new(digest());
    for (attempt, delay) in [Some(1000), Some(2000), Some(4000), Some(8000), None]
        .into_iter()
        .enumerate()
    {
        state.exited(ExitReason::Crashed, 0, 0);
        assert_eq!(state.failures, attempt as u32 + 1);
        assert_eq!(state.next_retry_at, delay);
    }
    assert_eq!(state.state, RunState::Failed);
    state.reset(digest());
    state.exited(ExitReason::Exited, 0, 0);
    assert_eq!(state.state, RunState::Exited);
    assert!(state.next_retry_at.is_none());
    let mut retry = TimeoutRetries::default();
    retry.after_pass(true, false, 0);
    assert_eq!(retry.next_at, Some(5000));
    retry.after_pass(true, false, 0);
    assert_eq!(retry.count, 1);
    retry.next_at = None;
    retry.after_pass(false, false, 0);
    assert_eq!(retry.count, 0);
}
#[test]
fn native_folder_scope_and_standard_utc() {
    let folder = Folder::new("/project".into(), None);
    let binding = RootBinding {
        folder: folder.clone(),
        root: Some("/repo".into()),
    };
    assert!(in_scope(Scope::User, None, true, Some(&folder), None));
    assert!(in_scope(
        Scope::Project,
        Some("/repo"),
        true,
        Some(&folder),
        Some(&binding)
    ));
    assert!(!in_scope(
        Scope::Project,
        Some("/other"),
        true,
        Some(&folder),
        Some(&binding)
    ));
    assert!(!in_scope(Scope::User, None, false, Some(&folder), None));
    assert_eq!(
        Timestamp::from_epoch_millis(0).unwrap().to_iso(),
        "1970-01-01T00:00:00.000Z"
    );
    assert_eq!(
        Timestamp::from_epoch_millis(253_402_300_799_999)
            .unwrap()
            .to_iso(),
        "9999-12-31T23:59:59.999Z"
    );
    assert!(Timestamp::from_epoch_millis(253_402_300_800_000).is_err());
}
#[test]
fn uuid_v4_entropy_and_format() {
    let mut set = BTreeSet::new();
    for _ in 0..1024 {
        let id = RunId::new().unwrap();
        let s = id.as_str();
        assert!(is_uuid(s));
        assert_eq!(&s[14..15], "4");
        assert!(matches!(s.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
        assert!(set.insert(id));
    }
    for s in [
        "",
        WS.trim_end_matches('1'),
        "00000000-0000-4000-8000-00000000000G",
    ] {
        assert!(!is_uuid(s));
    }
}
#[test]
fn stale_run_and_folder_changes_revoke_mutation() {
    let r = Registry::new();
    r.publish(snapshot("/project")).unwrap();
    let epoch = r.begin().unwrap();
    r.publish_roots(
        epoch,
        BTreeMap::from([(
            WS.into(),
            RootBinding {
                folder: Folder::new("/project".into(), None),
                root: Some("/root".into()),
            },
        )]),
    )
    .unwrap();
    let id = RunId::new().unwrap();
    let a = r
        .register(
            epoch,
            "project:a".into(),
            id.clone(),
            Scope::Project,
            Some("/root".into()),
            vec![Allow::ScriptHtml],
        )
        .unwrap();
    assert!(a.with_pane(PANE, || ()).is_ok());
    assert!(a.with_allow(Some(PANE), Allow::ScriptHtml, || ()).is_ok());
    assert!(a.with_allow(None, Allow::AgentStart, || ()).is_err());
    r.publish(snapshot("/changed")).unwrap();
    assert!(
        a.with_pane(PANE, || panic!("out of scope mutation"))
            .is_err()
    );
    assert!(r.revoke("project:a", &id));
    assert!(!r.revoke("project:a", &id));
    assert!(!a.is_current());
    let b = r
        .register(
            epoch,
            "user:a".into(),
            RunId::new().unwrap(),
            Scope::User,
            None,
            vec![],
        )
        .unwrap();
    assert!(b.with_pane(PANE, || ()).is_ok());
    r.stop();
    assert!(!b.is_current());
    let next = r.begin().unwrap();
    assert_ne!(epoch, next);
    assert!(!b.is_current());
    assert!(
        r.register(
            epoch,
            "user:b".into(),
            RunId::new().unwrap(),
            Scope::User,
            None,
            vec![]
        )
        .is_err()
    );
}
#[test]
fn invalid_snapshot_closes_scope_and_does_not_partially_publish() {
    let r = Registry::new();
    r.publish(snapshot("/project")).unwrap();
    let epoch = r.begin().unwrap();
    let a = r
        .register(
            epoch,
            "user:a".into(),
            RunId::new().unwrap(),
            Scope::User,
            None,
            vec![],
        )
        .unwrap();
    let mut invalid = snapshot("/project");
    invalid.workspaces[0].id = "not-uuid".into();
    assert!(r.publish(invalid).is_err());
    assert!(r.snapshot().panes.is_empty());
    assert!(a.with_pane(PANE, || ()).is_err());
    let mut invalid = snapshot("/project");
    invalid.panes[0].value = json!({});
    assert!(invalid.validate().is_err());
    let mut invalid = snapshot("/project");
    invalid.workspaces.push(invalid.workspaces[0].clone());
    assert!(invalid.validate().is_err());
}
#[test]
fn stop_serializes_after_guarded_mutation_and_then_rejects_late_work() {
    let r = Registry::new();
    let epoch = r.begin().unwrap();
    let a = r
        .register(
            epoch,
            "user:a".into(),
            RunId::new().unwrap(),
            Scope::User,
            None,
            vec![],
        )
        .unwrap();
    let (entered, wait_enter) = mpsc::channel();
    let (leave, wait_leave) = mpsc::channel();
    let a2 = a.clone();
    let worker = std::thread::spawn(move || {
        a2.with_run(|| {
            entered.send(()).unwrap();
            wait_leave.recv().unwrap();
        })
    });
    wait_enter.recv().unwrap();
    let (stopped, wait_stop) = mpsc::channel();
    let r2 = r.clone();
    let stop = std::thread::spawn(move || {
        r2.stop();
        stopped.send(()).unwrap();
    });
    // Mutex ordering, without relying on a sleep to decide whether stop ran.
    assert!(wait_stop.try_recv().is_err());
    leave.send(()).unwrap();
    worker.join().unwrap().unwrap();
    wait_stop.recv().unwrap();
    stop.join().unwrap();
    assert!(a.with_run(|| panic!("late")).is_err());
}
#[test]
fn registry_admission_is_finite_and_authorities_do_not_keep_domain_alive() {
    let r = Registry::new();
    let epoch = r.begin().unwrap();
    let mut first = None;
    for i in 0..RUNS_MAX {
        let a = r
            .register(
                epoch,
                format!("user:a{i}"),
                RunId::new().unwrap(),
                Scope::User,
                None,
                vec![],
            )
            .unwrap();
        if i == 0 {
            first = Some(a);
        }
    }
    assert_eq!(
        r.register(
            epoch,
            "user:extra".into(),
            RunId::new().unwrap(),
            Scope::User,
            None,
            vec![]
        )
        .unwrap_err(),
        ModelError::Limit
    );
    let weak = Arc::new(first.unwrap());
    drop(r);
    assert!(!weak.is_current());
}

#[test]
fn invalid_snapshot_revokes_non_pane_authority_and_blocks_admission() {
    let r = Registry::new();
    let epoch = r.begin().unwrap();
    let a = r
        .register(
            epoch,
            "user:a".into(),
            RunId::new().unwrap(),
            Scope::User,
            None,
            vec![Allow::AgentStart],
        )
        .unwrap();
    let mut invalid = snapshot("/project");
    invalid.workspaces[0].id = "not-uuid".into();
    assert!(r.publish(invalid).is_err());
    assert!(a.with_run(|| panic!("late non-pane mutation")).is_err());
    assert!(
        a.with_allow(None, Allow::AgentStart, || panic!("late allowed mutation"))
            .is_err()
    );
    assert!(
        r.register(
            r.epoch(),
            "user:b".into(),
            RunId::new().unwrap(),
            Scope::User,
            None,
            vec![]
        )
        .is_err()
    );
    r.publish(snapshot("/project")).unwrap();
    assert!(!a.is_current());
    assert!(
        r.register(
            epoch,
            "user:c".into(),
            RunId::new().unwrap(),
            Scope::User,
            None,
            vec![]
        )
        .is_err()
    );
    let epoch = r.begin().unwrap();
    assert!(
        r.register(
            epoch,
            "user:d".into(),
            RunId::new().unwrap(),
            Scope::User,
            None,
            vec![]
        )
        .is_ok()
    );
}

#[test]
fn native_snapshot_rejects_aggregate_nodes_nil_and_payload_depth() {
    let mut input = snapshot("/project");
    input.workspaces[0].id = "00000000-0000-0000-0000-000000000000".into();
    assert!(input.validate().is_err());
    let mut input = snapshot("/project");
    input.panes[0].value["extra"] = Value::Array(vec![Value::Null; 40_000]);
    assert!(input.validate().is_ok());
    input.panes.push(Pane{id:"00000000-0000-4000-8000-000000000003".into(),workspace_id:WS.into(),value:json!({"id":"00000000-0000-4000-8000-000000000003","workspaceId":WS,"extra":vec![Value::Null;40_000]})});
    assert!(input.validate().is_err());
    let mut input = snapshot("/project");
    let mut value = Value::Null;
    for _ in 0..44 {
        value = Value::Array(vec![value]);
    }
    input.panes[0].value["extra"] = value.clone();
    assert!(input.validate().is_ok());
    input.panes[0].value["extra"] = Value::Array(vec![Value::Array(vec![value])]);
    assert!(input.validate().is_err());
}

#[test]
fn registration_selectors_only_accept_canonical_non_nil_workspace_uuids() {
    use sodashitsu_extension_host::controller::registration::RegistrationTarget;
    assert_eq!(RegistrationTarget::User.scope(), Scope::User);
    let project = RegistrationTarget::project(WS).unwrap();
    assert_eq!(project.scope(), Scope::Project);
    for invalid in [
        "",
        "bad",
        "00000000-0000-0000-0000-000000000000",
        "00000000-0000-4000-8000-0000000000AA",
        "/arbitrary/root",
    ] {
        assert!(RegistrationTarget::project(invalid).is_err());
    }
}
