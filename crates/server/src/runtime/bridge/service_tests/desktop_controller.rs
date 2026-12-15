//! Actual settings CAS with an abandoned HTTP observer; no OS desktop capture.
use super::*;
use crate::runtime::desktop_share::settle_settings;
use sodashitsu_protocol::desktop_view::{Policy, SetPolicy};
use std::time::Duration;

#[tokio::test]
async fn accepted_settings_settler_keeps_actual_lease_after_observer_is_dropped() {
    let f = Fixture::new().await;
    let shared = f.shared();
    let lease = shared.clients.register(&shared.auth, f.f.secret()).unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    let observer = shared.clients.register(&shared.auth, f.f.secret()).unwrap();
    let observer_grant = observer.grant(&shared.auth).unwrap();
    let before = shared.desktop_settings.get(&observer_grant).unwrap();
    let policy = Policy {
        enabled: true,
        allow_input: false,
        allow_clipboard: false,
        allow_audio: false,
    };
    let receipt = shared
        .desktop_settings
        .change(
            grant.clone(),
            SetPolicy {
                expected_revision: before.revision,
                policy,
            },
            true,
        )
        .unwrap();
    let detached = settle_settings(receipt, lease);
    // On this current-thread runtime neither the worker nor settler has been
    // polled since acceptance. Dropping the response observer must not remove
    // the actual lease while the accepted CAS is still queued.
    drop(detached);
    assert!(grant.normal_session());
    let saved = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let current = shared.desktop_settings.get(&observer_grant).unwrap();
            if current.revision != before.revision {
                break current;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(saved.policy, policy);
    // The accepted write was a genuine CAS: retrying its former revision fails.
    assert!(
        shared
            .desktop_settings
            .change(
                observer_grant.clone(),
                SetPolicy {
                    expected_revision: before.revision,
                    policy
                },
                true
            )
            .unwrap()
            .await
            .unwrap()
            .is_err()
    );
    drop((grant, observer, shared));
    f.finish().await;
}

#[tokio::test]
async fn live_observer_receives_lease_through_response_metadata() {
    let f = Fixture::new().await;
    let shared = f.shared();
    let lease = shared.clients.register(&shared.auth, f.f.secret()).unwrap();
    let grant = lease.grant(&shared.auth).unwrap();
    let before = shared.desktop_settings.get(&grant).unwrap();
    let receipt = shared
        .desktop_settings
        .change(
            grant.clone(),
            SetPolicy {
                expected_revision: before.revision,
                policy: Policy {
                    enabled: true,
                    allow_input: false,
                    allow_clipboard: false,
                    allow_audio: false,
                },
            },
            true,
        )
        .unwrap();
    let (result, lease) = settle_settings(receipt, lease).await.unwrap();
    assert!(result.unwrap().unwrap().policy.enabled);
    assert!(grant.normal_session());
    drop(lease);
    assert!(!grant.normal_session());
    drop((grant, shared));
    f.finish().await;
}
