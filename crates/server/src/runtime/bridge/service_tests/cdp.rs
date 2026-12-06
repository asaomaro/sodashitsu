//! Real session/lease and durable device owner; no browser or OS source.
use super::*;
use crate::runtime::cdp_share::{
    authority::ViewerLife,
    devices::{Operation, Reply},
};
use std::sync::{Arc, Mutex};

#[tokio::test]
async fn accepted_forget_survives_viewer_close_and_never_persists_secret() {
    let f = Fixture::new().await;
    let shared = f.shared();
    let lease = Arc::new(shared.clients.register(&shared.auth, f.f.secret()).unwrap());
    let grant = lease.grant(&shared.auth).unwrap();
    let life = ViewerLife::new(grant.clone(), None);
    let source = Arc::new(Mutex::new(true));
    let store = &shared.cdp.owner.store;
    let registered = life
        .publish(|| {
            store.submit_admitted(
                Operation::Register {
                    title: "fixture".into(),
                },
                grant.clone(),
                lease.clone(),
                Some(source),
            )
        })
        .unwrap()
        .unwrap()
        .await
        .unwrap()
        .unwrap();
    let Reply::Registered { device, secret } = registered else {
        panic!("register receipt")
    };
    assert!(store.verify(device.id, &secret).unwrap().is_some());
    let bytes = std::fs::read(f.f.config.state_dir.join("cdp-devices.json")).unwrap();
    assert!(!bytes.windows(secret.len()).any(|v| v == secret.as_bytes()));
    let receipt = life
        .publish(|| {
            store.submit_admitted(
                Operation::Forget { id: device.id },
                grant.clone(),
                lease.clone(),
                None,
            )
        })
        .unwrap()
        .unwrap();
    assert!(matches!(
        store.verify(device.id, &secret),
        Err(crate::runtime::Error::Busy)
    ));
    life.retire();
    drop(lease);
    drop(grant);
    assert!(matches!(receipt.await.unwrap().unwrap(), Reply::Forgotten));
    assert!(store.verify(device.id, &secret).unwrap().is_none());
    drop((life, shared));
    f.finish().await;
}

#[tokio::test]
async fn lost_source_before_registration_commit_never_gets_a_credential() {
    let f = Fixture::new().await;
    let shared = f.shared();
    let lease = Arc::new(shared.clients.register(&shared.auth, f.f.secret()).unwrap());
    let grant = lease.grant(&shared.auth).unwrap();
    let life = ViewerLife::new(grant.clone(), None);
    let source = Arc::new(Mutex::new(true));
    let store = &shared.cdp.owner.store;
    let receipt = life
        .publish(|| {
            store.submit_admitted(
                Operation::Register {
                    title: "fixture".into(),
                },
                grant,
                lease.clone(),
                Some(source.clone()),
            )
        })
        .unwrap()
        .unwrap();
    // No await has occurred since queue admission on this current-thread test.
    *source.lock().unwrap() = false;
    assert!(receipt.await.unwrap().is_err());
    assert!(store.list().unwrap().is_empty());
    drop((life, lease, shared));
    f.finish().await;
}

#[tokio::test]
async fn one_shot_invite_resident_stop_reselect_and_forget_are_owned() {
    use sodashitsu_protocol::desktop_cdp::{Bridge, Viewer};
    use tokio::sync::mpsc;
    let f = Fixture::new().await;
    let shared = f.shared();
    let owner = shared.cdp.owner.clone();
    let lease = Arc::new(shared.clients.register(&shared.auth, f.f.secret()).unwrap());
    let grant = lease.grant(&shared.auth).unwrap();
    let life = ViewerLife::new(grant.clone(), None);
    let (viewer_tx, mut viewer_rx) = mpsc::channel(16);
    let viewer = owner
        .add_viewer(grant, lease.clone(), life.clone(), false, None, viewer_tx)
        .unwrap();
    let initial = viewer_rx.recv().await.unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&initial.text).unwrap()["type"],
        "status"
    );
    assert!(owner.viewer(viewer, Viewer::Invite).unwrap());
    let invite = viewer_rx.recv().await.unwrap();
    let token = serde_json::from_str::<serde_json::Value>(&invite.text).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let source = Arc::new(Mutex::new(true));
    let (bridge_tx, mut bridge_rx) = mpsc::channel(16);
    let (priority_tx, mut priority_rx) = mpsc::channel(1);
    let bridge = owner.add_bridge(source, bridge_tx, priority_tx).unwrap();
    owner
        .first(
            bridge,
            Bridge::Hello {
                token: token.clone(),
                title: "isolated".into(),
                allow_input: true,
                allow_fit: true,
                remember: true,
            },
        )
        .unwrap();
    let registered_out = tokio::time::timeout(std::time::Duration::from_secs(5), bridge_rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(registered_out.proof.publish(|| ()).is_some());
    let registered: serde_json::Value = serde_json::from_str(&registered_out.text).unwrap();
    // A real socket releases the credential's retained lease after sending it.
    drop(registered_out);
    assert_eq!(registered["type"], "registered");
    let device = Uuid::parse_str(registered["deviceId"].as_str().unwrap()).unwrap();
    let secret = registered["secret"].as_str().unwrap().to_owned();
    let ready = bridge_rx.recv().await.unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&ready.text).unwrap()["type"],
        "ready"
    );
    let start = bridge_rx.recv().await.unwrap();
    let start: serde_json::Value = serde_json::from_str(&start.text).unwrap();
    let share = Uuid::parse_str(start["shareId"].as_str().unwrap()).unwrap();
    let replay_source = Arc::new(Mutex::new(true));
    let (replay_tx, _) = mpsc::channel(2);
    let (replay_priority, _) = mpsc::channel(1);
    let replay = owner
        .add_bridge(replay_source, replay_tx, replay_priority)
        .unwrap();
    assert!(
        owner
            .first(
                replay,
                Bridge::Hello {
                    token,
                    title: "other".into(),
                    allow_input: false,
                    allow_fit: false,
                    remember: false
                }
            )
            .is_err()
    );
    owner.remove_bridge(replay);
    assert!(!owner.viewer(viewer, Viewer::Stop).unwrap());
    let stop = priority_rx.recv().await.unwrap();
    let stop: serde_json::Value = serde_json::from_str(&stop.text).unwrap();
    assert_eq!(stop["shareId"], share.to_string());
    owner.remove_viewer(viewer);
    assert!(
        owner
            .bridge(
                bridge,
                Bridge::Frame {
                    share_id: Some(share),
                    seq: 1,
                    width: 1,
                    height: 1,
                    data: "AAAA".into()
                }
            )
            .is_ok()
    );
    assert!(
        owner
            .bridge(
                bridge,
                Bridge::Frame {
                    share_id: Some(Uuid::new_v4()),
                    seq: 1,
                    width: 1,
                    height: 1,
                    data: "AAAA".into()
                }
            )
            .is_err()
    );
    owner
        .bridge(bridge, Bridge::Stopped { share_id: share })
        .unwrap();
    let lease2 = Arc::new(shared.clients.register(&shared.auth, f.f.secret()).unwrap());
    let grant2 = lease2.grant(&shared.auth).unwrap();
    let life2 = ViewerLife::new(grant2.clone(), None);
    let (tx2, mut rx2) = mpsc::channel(16);
    let viewer2 = owner
        .add_viewer(grant2, lease2.clone(), life2.clone(), false, None, tx2)
        .unwrap();
    let _ = rx2.recv().await.unwrap();
    assert!(
        owner
            .viewer(viewer2, Viewer::Connect { device_id: device })
            .unwrap()
    );
    let next = bridge_rx.recv().await.unwrap();
    let next: serde_json::Value = serde_json::from_str(&next.text).unwrap();
    assert_ne!(next["shareId"], share.to_string());
    assert!(
        !owner
            .viewer(viewer2, Viewer::Forget { device_id: device })
            .unwrap()
    );
    owner.remove_viewer(viewer2);
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while owner.store.list().unwrap().iter().any(|v| v.id == device) {
            tokio::task::yield_now().await
        }
    })
    .await
    .unwrap();
    assert!(owner.store.verify(device, &secret).unwrap().is_none());
    owner.remove_bridge(bridge);
    drop((
        viewer_rx,
        bridge_rx,
        priority_rx,
        rx2,
        life,
        life2,
        lease,
        lease2,
        owner,
        shared,
    ));
    f.finish().await;
}

#[tokio::test]
async fn accepted_registration_keeps_recipient_lease_after_viewer_leaves_without_starting_old_share()
 {
    use sodashitsu_protocol::desktop_cdp::{Bridge, Viewer};
    use std::time::Duration;
    use tokio::sync::mpsc;
    let f = Fixture::new().await;
    let shared = f.shared();
    let owner = shared.cdp.owner.clone();
    let lease = Arc::new(shared.clients.register(&shared.auth, f.f.secret()).unwrap());
    let grant = lease.grant(&shared.auth).unwrap();
    let life = ViewerLife::new(grant.clone(), None);
    let (viewer_tx, mut viewer_rx) = mpsc::channel(8);
    let viewer = owner
        .add_viewer(grant, lease.clone(), life.clone(), false, None, viewer_tx)
        .unwrap();
    let _ = viewer_rx.recv().await.unwrap();
    owner.viewer(viewer, Viewer::Invite).unwrap();
    let invite = viewer_rx.recv().await.unwrap();
    let token = serde_json::from_str::<serde_json::Value>(&invite.text).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let source = Arc::new(Mutex::new(true));
    let (bridge_tx, mut bridge_rx) = mpsc::channel(8);
    let (priority_tx, _priority_rx) = mpsc::channel(1);
    let bridge = owner.add_bridge(source, bridge_tx, priority_tx).unwrap();
    owner
        .first(
            bridge,
            Bridge::Hello {
                token,
                title: "late".into(),
                allow_input: false,
                allow_fit: false,
                remember: true,
            },
        )
        .unwrap();
    // The current-thread worker cannot run until this test yields.
    owner.remove_viewer(viewer);
    drop(lease);
    let registered = tokio::time::timeout(Duration::from_secs(5), bridge_rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&registered.text).unwrap()["type"],
        "registered"
    );
    assert_eq!(registered.proof.publish(|| 42), Some(42));
    drop(registered);
    let ready = bridge_rx.recv().await.unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&ready.text).unwrap()["type"],
        "ready"
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(30), bridge_rx.recv())
            .await
            .is_err()
    );
    owner.remove_bridge(bridge);
    drop((viewer_rx, bridge_rx, life, owner, shared));
    f.finish().await;
}

#[tokio::test]
async fn control_off_preempts_queued_input_and_viewport_fences_old_coordinates() {
    use crate::runtime::cdp_share::next_bridge_output;
    use sodashitsu_protocol::desktop_cdp::{Bridge, Button, Input, PointerEvent, Viewer, Viewport};
    use tokio::sync::mpsc;
    let f = Fixture::new().await;
    let shared = f.shared();
    let owner = shared.cdp.owner.clone();
    let lease = Arc::new(shared.clients.register(&shared.auth, f.f.secret()).unwrap());
    let grant = lease.grant(&shared.auth).unwrap();
    let life = ViewerLife::new(grant.clone(), None);
    let (viewer_tx, mut viewer_rx) = mpsc::channel(16);
    let viewer = owner
        .add_viewer(grant, lease.clone(), life.clone(), false, None, viewer_tx)
        .unwrap();
    let _ = viewer_rx.recv().await.unwrap();
    owner.viewer(viewer, Viewer::Invite).unwrap();
    let invite = viewer_rx.recv().await.unwrap();
    let token = serde_json::from_str::<serde_json::Value>(&invite.text).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let source = Arc::new(Mutex::new(true));
    let (bridge_tx, mut bridge_rx) = mpsc::channel(8);
    let (priority_tx, mut urgent_rx) = mpsc::channel(1);
    let bridge = owner.add_bridge(source, bridge_tx, priority_tx).unwrap();
    owner
        .first(
            bridge,
            Bridge::Hello {
                token,
                title: "fixture".into(),
                allow_input: true,
                allow_fit: true,
                remember: false,
            },
        )
        .unwrap();
    let paired = bridge_rx.recv().await.unwrap();
    assert!(paired.proof.publish(|| ()).is_some());
    // Existing 1×1 JPEG smoke fixture. The viewport metadata is independent.
    owner.bridge(bridge,Bridge::Frame{share_id:None,seq:1,width:800,height:600,data:"/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/wAALCAABAAEBAREA/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/9oACAEBAAA/ACv/2Q==".into()}).unwrap();
    let frame = loop {
        let item = viewer_rx.recv().await.unwrap();
        if serde_json::from_str::<serde_json::Value>(&item.text).unwrap()["type"] == "frame" {
            break item;
        }
    };
    assert!(frame.proof.publish(|| ()).is_some());
    owner.viewer(viewer, Viewer::Ack { seq: 1 }).unwrap();
    let _ack = bridge_rx.recv().await.unwrap();
    owner
        .viewer(viewer, Viewer::Control { enabled: true })
        .unwrap();
    let on = bridge_rx.recv().await.unwrap();
    owner
        .viewer(
            viewer,
            Viewer::Input {
                input: Input::Pointer {
                    event: PointerEvent::Pressed,
                    x: 10.0,
                    y: 10.0,
                    button: Button::Left,
                    buttons: 1,
                    modifiers: 0,
                    click_count: 1,
                    delta_x: 0.0,
                    delta_y: 0.0,
                },
            },
        )
        .unwrap();
    let old_input = bridge_rx.recv().await.unwrap();
    assert!(on.proof.publish(|| std::task::Poll::Ready(1)).is_some());
    assert!(old_input.proof.publish(|| ()).is_some());
    owner
        .viewer(
            viewer,
            Viewer::Input {
                input: Input::Pointer {
                    event: PointerEvent::Released,
                    x: 10.0,
                    y: 10.0,
                    button: Button::Left,
                    buttons: 0,
                    modifiers: 0,
                    click_count: 1,
                    delta_x: 0.0,
                    delta_y: 0.0,
                },
            },
        )
        .unwrap();
    owner
        .viewer(
            viewer,
            Viewer::Viewport {
                size: Some(Viewport {
                    width: 640,
                    height: 480,
                }),
            },
        )
        .unwrap();
    let release = next_bridge_output(&mut bridge_rx, &mut urgent_rx)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&release.text).unwrap()["input"]["event"],
        "mouseReleased"
    );
    assert!(release.proof.publish(|| ()).is_some());
    assert!(old_input.proof.publish(|| ()).is_none());
    assert!(on.proof.publish(|| ()).is_some());
    owner
        .viewer(viewer, Viewer::Control { enabled: false })
        .unwrap();
    let off = next_bridge_output(&mut bridge_rx, &mut urgent_rx)
        .await
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&off.text).unwrap();
    assert_eq!(value["type"], "control");
    assert_eq!(value["enabled"], false);
    assert!(off.proof.publish(|| std::task::Poll::Ready(1)).is_some());
    assert!(on.proof.publish(|| ()).is_none());
    assert!(frame.proof.publish(|| ()).is_some());
    let old_viewport = next_bridge_output(&mut bridge_rx, &mut urgent_rx)
        .await
        .unwrap();
    assert!(old_viewport.proof.obsolete());
    assert!(old_viewport.proof.publish(|| ()).is_none());
    owner.remove_viewer(viewer);
    owner.remove_bridge(bridge);
    drop((
        viewer_rx,
        bridge_rx,
        urgent_rx,
        frame,
        on,
        old_input,
        off,
        old_viewport,
        life,
        lease,
        owner,
        shared,
    ));
    f.finish().await;
}

#[tokio::test]
async fn failed_accepted_forget_invalidates_actual_share_gate() {
    use crate::runtime::cdp_share::authority::ShareLife;
    let f = Fixture::new().await;
    let shared = f.shared();
    let lease = Arc::new(shared.clients.register(&shared.auth, f.f.secret()).unwrap());
    let grant = lease.grant(&shared.auth).unwrap();
    let life = ViewerLife::new(grant.clone(), None);
    let source = Arc::new(Mutex::new(true));
    let store = &shared.cdp.owner.store;
    let receipt = life
        .publish(|| {
            store.submit_admitted(
                Operation::Register {
                    title: "fixture".into(),
                },
                grant.clone(),
                lease.clone(),
                Some(source.clone()),
            )
        })
        .unwrap()
        .unwrap();
    let Reply::Registered { device, secret } = receipt.await.unwrap().unwrap() else {
        panic!("register receipt")
    };
    let gate = ShareLife::new(life.clone(), source, store.observe_available());
    assert_eq!(gate.publish(|| 42), Some(42));
    std::fs::write(f.f.config.state_dir.join("cdp-devices.json"), b"{broken").unwrap();
    let receipt = life
        .publish(|| {
            store.submit_admitted(
                Operation::Forget { id: device.id },
                grant,
                lease.clone(),
                None,
            )
        })
        .unwrap()
        .unwrap();
    assert!(matches!(
        store.verify(device.id, &secret),
        Err(crate::runtime::Error::Busy)
    ));
    assert!(receipt.await.unwrap().is_err());
    assert!(!store.available());
    assert!(gate.publish(|| std::task::Poll::Ready(42)).is_none());
    assert!(store.verify(device.id, &secret).is_err());
    drop((gate, life, lease, shared));
    f.finish().await;
}

#[tokio::test]
async fn initial_status_failure_retires_viewer_and_releases_client_lease() {
    use tokio::sync::mpsc;

    let f = Fixture::new().await;
    let shared = f.shared();
    let baseline = shared.clients.count();
    let lease = Arc::new(shared.clients.register(&shared.auth, f.f.secret()).unwrap());
    assert_eq!(shared.clients.count(), baseline + 1);
    let grant = lease.grant(&shared.auth).unwrap();
    let life = ViewerLife::new(grant.clone(), None);
    let (tx, rx) = mpsc::channel(1);
    drop(rx);

    let result = shared
        .cdp
        .owner
        .add_viewer(grant, lease.clone(), life.clone(), false, None, tx);
    assert!(matches!(result, Err(crate::runtime::Error::Closed)));
    assert!(life.publish(|| ()).is_none());
    // Once the caller gives up its own handle there must be no hidden owner copy.
    drop(lease);
    assert_eq!(shared.clients.count(), baseline);
    drop((life, shared));
    // Fixture::finish asserts the actual server's graceful shutdown is complete.
    f.finish().await;
}
