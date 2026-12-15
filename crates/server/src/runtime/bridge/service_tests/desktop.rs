//! Real local settings writer, authenticated root grant and B actor; no OS capture.
use super::*;
use crate::runtime::desktop_share::worker::SourceGate;
use sodashitsu_protocol::desktop_view::{Policy, SetPolicy};

#[tokio::test]
async fn only_admitted_current_local_policy_change_retires_a_live_source() {
    let f = Fixture::new().await;
    let shared = f.shared();
    let local = shared.clients.register(&shared.auth, f.f.secret()).unwrap();
    let grant = local.grant(&shared.auth).unwrap();
    let store = &shared.desktop_settings;
    let enabled = Policy {
        enabled: true,
        allow_input: true,
        allow_clipboard: false,
        allow_audio: false,
    };
    let initial = store.get(&grant).unwrap();
    let current = store
        .change(
            grant.clone(),
            SetPolicy {
                expected_revision: initial.revision,
                policy: enabled,
            },
            true,
        )
        .unwrap()
        .await
        .unwrap()
        .unwrap();
    let peer = f.peer().await;
    let link = Uuid::new_v4();
    let realm = f
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = f.realms.actor(link, realm.realm_id).unwrap();
    let remote = shared
        .clients
        .register(&shared.auth, actor.secret().unwrap())
        .unwrap();
    let remote_grant = remote.grant(&shared.auth).unwrap();
    let gate = SourceGate::new(
        remote_grant.clone(),
        Some(actor.downgrade()),
        store.observe_current(),
        current.clone(),
        store.observe_availability(),
        store.observe_source_generation(),
    )
    .unwrap();
    assert_eq!(gate.publish(|| 42), Some(42));
    let off = Policy {
        enabled: false,
        allow_input: false,
        allow_clipboard: false,
        allow_audio: false,
    };
    assert!(
        store
            .change(
                remote_grant,
                SetPolicy {
                    expected_revision: current.revision,
                    policy: off
                },
                false
            )
            .is_err()
    );
    assert!(
        store
            .change(
                grant.clone(),
                SetPolicy {
                    expected_revision: current.revision,
                    policy: off
                },
                false
            )
            .is_err()
    );
    assert!(
        store
            .change(
                grant.clone(),
                SetPolicy {
                    expected_revision: Some(Uuid::new_v4()),
                    policy: off
                },
                true
            )
            .unwrap()
            .await
            .unwrap()
            .is_err()
    );
    assert_eq!(gate.publish(|| 42), Some(42));
    let pending = store
        .change(
            grant.clone(),
            SetPolicy {
                expected_revision: current.revision,
                policy: off,
            },
            true,
        )
        .unwrap();
    // The accepted job has not been polled yet on this current-thread test.
    // New source admission is already blocked, while the current source is
    // retained until the worker has validated the actual file and grant.
    let mut acquired = false;
    let attempted = SourceGate::admit(
        remote.grant(&shared.auth).unwrap(),
        Some(actor.downgrade()),
        store.observe_current(),
        current.clone(),
        store.observe_availability(),
        store.observe_source_generation(),
        || {
            acquired = true;
            Some(())
        },
    );
    assert!(attempted.is_none());
    assert!(!acquired);
    assert_eq!(gate.publish(|| 42), Some(42));
    let disabled = pending.await.unwrap().unwrap();
    assert!(!disabled.policy.enabled);
    assert_eq!(gate.publish(|| 42), None);
    assert_eq!(store.get(&grant).unwrap(), disabled);
    drop((gate, remote, actor, peer, local, shared));
    f.finish().await;
}

#[tokio::test]
async fn revoked_actual_client_during_partial_input_is_unknown_and_cannot_append_release() {
    use crate::runtime::desktop_share::line_writer::{Cleanup, LineWriter, Outcome};
    use std::time::{Duration, Instant};
    let f = Fixture::new().await;
    let shared = f.shared();
    let peer = f.peer().await;
    let link = Uuid::new_v4();
    let realm = f
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = f.realms.actor(link, realm.realm_id).unwrap();
    let mut lease = Some(
        shared
            .clients
            .register(&shared.auth, actor.secret().unwrap())
            .unwrap(),
    );
    let grant = lease.as_ref().unwrap().grant(&shared.auth).unwrap();
    let snapshot = sodashitsu_protocol::desktop_view::SettingsSnapshot {
        revision: Some(Uuid::new_v4()),
        policy: Policy {
            enabled: true,
            allow_input: true,
            allow_clipboard: false,
            allow_audio: false,
        },
    };
    let (_policy, watch) = tokio::sync::watch::channel(snapshot.clone());
    let (_available, availability) = tokio::sync::watch::channel(true);
    let (_generation, generation) = tokio::sync::watch::channel((Uuid::new_v4(), false));
    let gate = SourceGate::new(
        grant,
        Some(actor.downgrade()),
        watch,
        snapshot,
        availability,
        generation,
    )
    .unwrap();
    let mut writer = LineWriter::new(Vec::<u8>::new());
    let mut calls = 0;
    let result = writer.send(
        b"{\"type\":\"input\"}\n",
        Instant::now() + Duration::from_secs(1),
        |pipe, bytes| {
            calls += 1;
            if calls == 1 {
                let result = gate.publish(|| std::io::Write::write(pipe, &bytes[..3]));
                drop(lease.take());
                result
            } else {
                gate.publish(|| std::io::Write::write(pipe, bytes))
            }
        },
    );
    assert_eq!(result, Outcome::Unknown);
    assert!(writer.poisoned());
    assert!(!writer.cleanup(Cleanup::Release, Instant::now() + Duration::from_secs(1)));
    drop((gate, writer, actor, peer, shared));
    f.finish().await;
}

#[tokio::test]
async fn external_disabled_policy_is_reconciled_and_explicit_cas_recovers() {
    let f = Fixture::new().await;
    let shared = f.shared();
    let local = shared.clients.register(&shared.auth, f.f.secret()).unwrap();
    let grant = local.grant(&shared.auth).unwrap();
    let enabled = Policy {
        enabled: true,
        allow_input: true,
        allow_clipboard: false,
        allow_audio: false,
    };
    let initial = shared.desktop_settings.get(&grant).unwrap();
    let current = shared
        .desktop_settings
        .change(
            grant.clone(),
            SetPolicy {
                expected_revision: initial.revision,
                policy: enabled,
            },
            true,
        )
        .unwrap()
        .await
        .unwrap()
        .unwrap();
    let peer = f.peer().await;
    let link = Uuid::new_v4();
    let realm = f
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = f.realms.actor(link, realm.realm_id).unwrap();
    let remote = shared
        .clients
        .register(&shared.auth, actor.secret().unwrap())
        .unwrap();
    let gate = SourceGate::new(
        remote.grant(&shared.auth).unwrap(),
        Some(actor.downgrade()),
        shared.desktop_settings.observe_current(),
        current.clone(),
        shared.desktop_settings.observe_availability(),
        shared.desktop_settings.observe_source_generation(),
    )
    .unwrap();
    let off = Policy {
        enabled: false,
        allow_input: false,
        allow_clipboard: false,
        allow_audio: false,
    };
    let external_revision = Uuid::new_v4();
    let path = f.f.config.state_dir.join("desktop-share.json");
    let changed = serde_json::json!({"schema_version":1,"revision":external_revision,"policy":off});
    std::fs::write(path, serde_json::to_vec(&changed).unwrap()).unwrap();
    assert!(
        shared
            .desktop_settings
            .change(
                grant.clone(),
                SetPolicy {
                    expected_revision: current.revision,
                    policy: off
                },
                true
            )
            .unwrap()
            .await
            .unwrap()
            .is_err()
    );
    let readback = shared.desktop_settings.get(&grant).unwrap();
    assert_eq!(readback.revision, Some(external_revision));
    assert_eq!(readback.policy, off);
    assert_eq!(gate.publish(|| 42), None);
    assert!(
        SourceGate::new(
            remote.grant(&shared.auth).unwrap(),
            Some(actor.downgrade()),
            shared.desktop_settings.observe_current(),
            readback.clone(),
            shared.desktop_settings.observe_availability(),
            shared.desktop_settings.observe_source_generation()
        )
        .is_none()
    );
    let recovered = shared
        .desktop_settings
        .change(
            grant.clone(),
            SetPolicy {
                expected_revision: readback.revision,
                policy: enabled,
            },
            true,
        )
        .unwrap()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recovered.policy, enabled);
    assert_ne!(recovered.revision, readback.revision);
    assert!(
        SourceGate::new(
            remote.grant(&shared.auth).unwrap(),
            Some(actor.downgrade()),
            shared.desktop_settings.observe_current(),
            recovered,
            shared.desktop_settings.observe_availability(),
            shared.desktop_settings.observe_source_generation()
        )
        .is_some()
    );
    drop((gate, remote, actor, peer, local, shared));
    f.finish().await;
}

#[tokio::test]
async fn malformed_external_policy_fails_closed_without_repair() {
    let f = Fixture::new().await;
    let shared = f.shared();
    let local = shared.clients.register(&shared.auth, f.f.secret()).unwrap();
    let grant = local.grant(&shared.auth).unwrap();
    let enabled = Policy {
        enabled: true,
        allow_input: true,
        allow_clipboard: false,
        allow_audio: false,
    };
    let initial = shared.desktop_settings.get(&grant).unwrap();
    let current = shared
        .desktop_settings
        .change(
            grant.clone(),
            SetPolicy {
                expected_revision: initial.revision,
                policy: enabled,
            },
            true,
        )
        .unwrap()
        .await
        .unwrap()
        .unwrap();
    let peer = f.peer().await;
    let link = Uuid::new_v4();
    let realm = f
        .realms
        .open(&peer.proof, link, Role::TerminalClient)
        .unwrap();
    let actor = f.realms.actor(link, realm.realm_id).unwrap();
    let remote = shared
        .clients
        .register(&shared.auth, actor.secret().unwrap())
        .unwrap();
    let gate = SourceGate::new(
        remote.grant(&shared.auth).unwrap(),
        Some(actor.downgrade()),
        shared.desktop_settings.observe_current(),
        current.clone(),
        shared.desktop_settings.observe_availability(),
        shared.desktop_settings.observe_source_generation(),
    )
    .unwrap();
    let path = f.f.config.state_dir.join("desktop-share.json");
    let malformed = b"{invalid";
    std::fs::write(&path, malformed).unwrap();
    assert!(
        shared
            .desktop_settings
            .change(
                grant.clone(),
                SetPolicy {
                    expected_revision: current.revision,
                    policy: enabled
                },
                true
            )
            .unwrap()
            .await
            .unwrap()
            .is_err()
    );
    assert!(shared.desktop_settings.get(&grant).is_err());
    assert_eq!(gate.publish(|| 42), None);
    assert!(
        SourceGate::new(
            remote.grant(&shared.auth).unwrap(),
            Some(actor.downgrade()),
            shared.desktop_settings.observe_current(),
            current,
            shared.desktop_settings.observe_availability(),
            shared.desktop_settings.observe_source_generation()
        )
        .is_none()
    );
    assert_eq!(std::fs::read(path).unwrap(), malformed);
    drop((gate, remote, actor, peer, local, shared));
    f.finish().await;
}
