#![cfg(feature = "controller")]
use sodashitsu_extension_host::{
    approval::Digest,
    config::{Allow, Scope},
    controller::model::*,
};
use sodashitsu_protocol::json_values::{Limits, normalize_text};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, mpsc},
};
const WS: &str = "00000000-0000-4000-8000-000000000001";
const PANE: &str = "00000000-0000-4000-8000-000000000002";
fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!("../../../fixtures/extensions/controller.json")).unwrap()
}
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
            wire: normalize_text(
                &format!("{{\"id\":\"{PANE}\",\"workspaceId\":\"{WS}\",\"agent\":null}}"),
                Limits::default(),
            )
            .unwrap(),
        }],
    }
}
fn digest() -> Digest {
    Digest::from_hex(&"0".repeat(64)).unwrap()
}
#[test]
fn original_exit_and_retry_transitions() {
    let f = fixture();
    assert_eq!(f["exits"].as_array().unwrap().len(), 100);
    for c in f["exits"].as_array().unwrap() {
        let mut s = Status::new(digest());
        s.failures = c["failures"].as_u64().unwrap() as u32;
        let reason = match c["reason"].as_str().unwrap() {
            "exited" => ExitReason::Exited,
            "crashed" => ExitReason::Crashed,
            "spawn_failed" => ExitReason::SpawnFailed,
            "bad_lines" => ExitReason::BadLines,
            "not_reading" => ExitReason::NotReading,
            _ => unreachable!(),
        };
        s.exited(reason, c["uptimeMs"].as_u64().unwrap(), 0);
        assert_eq!(
            s.state.as_str(),
            c["expected"]["state"].as_str().unwrap(),
            "{c}"
        );
        assert_eq!(u64::from(s.failures), c["expected"]["failures"]);
        assert_eq!(s.next_retry_at, c["expected"]["nextRetryAt"].as_u64());
    }
    assert_eq!(f["retries"].as_array().unwrap().len(), 20);
    for c in f["retries"].as_array().unwrap() {
        let mut s = TimeoutRetries {
            count: c["previous"].as_u64().unwrap() as u8,
            next_at: None,
        };
        s.after_pass(
            c["saw"].as_bool().unwrap(),
            c["stopped"].as_bool().unwrap(),
            0,
        );
        assert_eq!(u64::from(s.count), c["expected"]["retries"]);
        assert_eq!(s.next_at, c["expected"]["timerMs"].as_u64());
    }
}
#[test]
fn original_scope_and_utc_bytes() {
    let f = fixture();
    assert_eq!(f["scopes"].as_array().unwrap().len(), 36);
    for c in f["scopes"].as_array().unwrap() {
        let current = Folder::new("/project".into(), None);
        let folder = if c["folder"] == "missing" {
            None
        } else {
            Some(Folder::new(
                if c["folder"] == "same" {
                    "/project"
                } else {
                    "/changed"
                }
                .into(),
                None,
            ))
        };
        let binding = folder.map(|folder| RootBinding {
            folder,
            root: c["root"].as_str().map(str::to_owned),
        });
        let scope = if c["scope"] == "user" {
            Scope::User
        } else {
            Scope::Project
        };
        assert_eq!(
            in_scope(
                scope,
                Some("/project"),
                c["hasPane"].as_bool().unwrap(),
                Some(&current),
                binding.as_ref()
            ),
            c["expected"].as_bool().unwrap(),
            "{c}"
        );
    }
    for c in f["dates"].as_array().unwrap() {
        assert_eq!(
            Timestamp::from_epoch_millis(c["ms"].as_u64().unwrap())
                .unwrap()
                .to_iso(),
            c["expected"].as_str().unwrap()
        );
    }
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
    invalid.panes[0].wire = normalize_text("{}", Limits::default()).unwrap();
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
