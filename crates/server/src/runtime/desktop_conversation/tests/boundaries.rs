use super::*;

fn request(registry: &Registry, device: Uuid, ticket: Uuid) -> Change {
    Change {
        device_id: device,
        boot_id: registry.boot_id(),
        operation_id: ticket,
        binding_revision: None,
        action: Action::Start {
            engine: Engine::Codex,
        },
    }
}

#[test]
fn registry_enforces_ticket_pending_and_receipt_boundaries_without_replay() {
    let now = Instant::now();
    let mut registry = Registry::new();
    let devices: Vec<_> = (0..TICKETS).map(|_| Uuid::new_v4()).collect();
    let tickets: Vec<_> = devices
        .iter()
        .map(|&device| registry.ticket(device, now).unwrap())
        .collect();
    assert_eq!(registry.ticket(devices[0], now), Some(tickets[0]));
    let extra = Uuid::new_v4();
    assert_eq!(registry.ticket(extra, now), None);
    let expired = now + TICKET_LIFETIME;
    let replacement = registry.ticket(devices[0], expired).unwrap();
    assert_ne!(replacement, tickets[0]);
    assert_eq!(
        registry.admit(&request(&registry, devices[0], tickets[0]), expired),
        Admission::Invalid
    );
    let mut wrong_boot = request(&registry, devices[0], replacement);
    wrong_boot.boot_id = Uuid::new_v4();
    assert_eq!(registry.admit(&wrong_boot, expired), Admission::Invalid);

    let first = request(&registry, devices[0], replacement);
    assert_eq!(registry.admit(&first, expired), Admission::Accepted);
    assert_eq!(
        registry.admit(&first, expired),
        Admission::Known(Receipt::Pending)
    );
    let second_ticket = registry.ticket(devices[0], expired).unwrap();
    assert_eq!(
        registry.admit(&request(&registry, devices[0], second_ticket), expired),
        Admission::Busy
    );
    let mut pending = vec![first.clone()];
    for &device in devices.iter().skip(1).take(IN_FLIGHT - 1) {
        let ticket = registry.ticket(device, expired).unwrap();
        let change = request(&registry, device, ticket);
        assert_eq!(registry.admit(&change, expired), Admission::Accepted);
        pending.push(change);
    }
    let ninth = devices[IN_FLIGHT];
    let ninth_ticket = registry.ticket(ninth, expired).unwrap();
    assert_eq!(
        registry.admit(&request(&registry, ninth, ninth_ticket), expired),
        Admission::Busy
    );
    registry.finish(
        first.device_id,
        first.operation_id,
        Outcome::Started,
        expired,
    );
    assert_eq!(
        registry.admit(&request(&registry, ninth, ninth_ticket), expired),
        Admission::Accepted
    );

    let mut full = Registry::new();
    let owner = Uuid::new_v4();
    let mut completed = Vec::new();
    for _ in 0..RECEIPTS {
        let ticket = full.ticket(owner, now).unwrap();
        let change = request(&full, owner, ticket);
        assert_eq!(full.admit(&change, now), Admission::Accepted);
        full.finish(owner, ticket, Outcome::Started, now);
        completed.push(change);
    }
    let next_ticket = full.ticket(owner, now).unwrap();
    let next = request(&full, owner, next_ticket);
    assert_eq!(full.admit(&next, now), Admission::Busy);
    assert_eq!(
        full.admit(&completed[0], now),
        Admission::Known(Receipt::Complete(Outcome::Started))
    );
    let later = now + RECEIPT_LIFETIME;
    assert_eq!(
        full.receipt(owner, completed[0].operation_id, later),
        Receipt::Missing
    );
    assert_eq!(full.admit(&completed[0], later), Admission::Invalid);
    assert_eq!(full.admit(&next, later), Admission::Invalid);
    let fresh_ticket = full.ticket(owner, later).unwrap();
    assert_ne!(fresh_ticket, next_ticket);
    assert_eq!(
        full.admit(&request(&full, owner, fresh_ticket), later),
        Admission::Accepted
    );
    let restarted = Registry::new();
    assert_ne!(restarted.boot_id(), full.boot_id());
    assert_ne!(restarted.boot_id(), completed[0].boot_id);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn separate_devices_reject_cross_target_writes_and_stop_independently() {
    let fixture = AgentHttpFixture::new().await;
    let bin = fixture.root.join("desktop-bin-boundaries");
    fixture::install(&bin, "codex");
    fixture
        .server
        .shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());
    let mut wire = Wire::open(&fixture).await;
    let before = wire.call("state_read", Value::Null).await;
    let before_workspaces = before["result"]["snapshot"]["workspaces"]
        .as_array()
        .unwrap();
    let original = before_workspaces
        .iter()
        .find(|workspace| workspace["id"] == fixture.workspace.to_string())
        .unwrap()
        .clone();

    let devices = [Uuid::new_v4(), Uuid::new_v4()];
    for device in devices {
        let current = wire.get(device).await;
        assert_eq!(current.state, State::Uncreated);
        let start = change_for(
            device,
            &current,
            Action::Start {
                engine: Engine::Codex,
            },
        );
        assert_ne!(wire.change(&start).await, Receipt::Missing);
        assert_eq!(wire.complete(&start).await, Outcome::Started);
    }
    let first = wire.state(devices[0], State::Ready).await;
    let second = wire.state(devices[1], State::Ready).await;
    let a = first.binding.as_ref().unwrap();
    let b = second.binding.as_ref().unwrap();
    assert_ne!(a.workspace_id, b.workspace_id);
    assert_ne!(a.pane_id, b.pane_id);
    assert_ne!(a.run_id, b.run_id);
    assert_ne!(a.agent_id.unwrap(), b.agent_id.unwrap());
    assert_ne!(a.pane_id, fixture.pane);
    assert_ne!(b.pane_id, fixture.pane);

    let path = |device: Uuid| {
        fixture
            .config
            .state_dir
            .join("desktop-work")
            .join(device.to_string())
    };
    let first_path = path(devices[0]);
    let second_path = path(devices[1]);
    assert_ne!(first_path, second_path);
    let first_pid = std::fs::read_to_string(first_path.join("started")).unwrap();
    let second_pid = std::fs::read_to_string(second_path.join("started")).unwrap();
    assert_ne!(first_pid, second_pid);
    assert!(std::fs::read(first_path.join("input")).unwrap().is_empty());
    assert!(std::fs::read(second_path.join("input")).unwrap().is_empty());

    for kind in 0..3 {
        let current = wire.state(devices[0], State::Ready).await;
        let binding = current.binding.as_ref().unwrap();
        let mut send = change_for(
            devices[0],
            &current,
            Action::Send {
                run_id: if kind == 0 { b.run_id } else { binding.run_id },
                agent_id: if kind == 1 {
                    b.agent_id.unwrap()
                } else {
                    binding.agent_id.unwrap()
                },
                text: "wrong target".into(),
            },
        );
        if kind == 2 {
            send.binding_revision = Some(b.binding_revision);
        }
        assert_ne!(wire.change(&send).await, Receipt::Missing);
        assert_eq!(wire.complete(&send).await, Outcome::NotSent);
        assert!(std::fs::read(first_path.join("input")).unwrap().is_empty());
        assert!(std::fs::read(second_path.join("input")).unwrap().is_empty());
    }
    let current = wire.state(devices[0], State::Ready).await;
    let binding = current.binding.as_ref().unwrap();
    let stop = change_for(
        devices[0],
        &current,
        Action::Stop {
            run_id: binding.run_id,
            agent_id: binding.agent_id.unwrap(),
        },
    );
    assert_ne!(wire.change(&stop).await, Receipt::Missing);
    assert_eq!(wire.complete(&stop).await, Outcome::Stopped);
    wire.state(devices[0], State::Stopped).await;

    let remaining = wire.state(devices[1], State::Ready).await;
    let binding = remaining.binding.as_ref().unwrap();
    let send = change_for(
        devices[1],
        &remaining,
        Action::Send {
            run_id: binding.run_id,
            agent_id: binding.agent_id.unwrap(),
            text: "still alive".into(),
        },
    );
    assert_ne!(wire.change(&send).await, Receipt::Missing);
    assert_eq!(wire.complete(&send).await, Outcome::Sent);
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if std::fs::read(second_path.join("input")).unwrap()
                == b"\x1b[200~still alive\x1b[201~\r"
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(std::fs::read(first_path.join("input")).unwrap().is_empty());
    let after = wire.call("state_read", Value::Null).await;
    let workspaces = after["result"]["snapshot"]["workspaces"]
        .as_array()
        .unwrap();
    assert_eq!(
        workspaces
            .iter()
            .find(|workspace| workspace["id"] == fixture.workspace.to_string())
            .unwrap(),
        &original
    );
    drop(wire);
    fixture.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn moved_native_runs_reject_old_actions_and_allow_restart_only_after_cleanup() {
    use crate::runtime::panes::Operation;
    use sodashitsu_domain::Edit;

    let fixture = AgentHttpFixture::new().await;
    let bin = fixture.root.join("desktop-bin-moved");
    fixture::install(&bin, "codex");
    fixture
        .server
        .shared
        .operator_requests
        .set_launch_path_for_test(bin.into_os_string());
    let shared = &fixture.server.shared;
    let secret = fixture.secret();
    let lease = shared
        .clients
        .register(&shared.auth, secret.clone())
        .unwrap();
    let mut wire = Wire::open(&fixture).await;

    for kind in 0..3 {
        let device = Uuid::new_v4();
        let empty = wire.get(device).await;
        assert_eq!(empty.state, State::Uncreated);
        let start = change_for(
            device,
            &empty,
            Action::Start {
                engine: Engine::Codex,
            },
        );
        assert_ne!(wire.change(&start).await, Receipt::Missing);
        assert_eq!(wire.complete(&start).await, Outcome::Started);
        let ready = wire.state(device, State::Ready).await;
        let binding = ready.binding.clone().unwrap();
        let actor = binding.agent_id.unwrap();
        let directory = fixture
            .config
            .state_dir
            .join("desktop-work")
            .join(device.to_string());
        let pid = std::fs::read_to_string(directory.join("started")).unwrap();
        let pid = pid.trim().parse::<u32>().unwrap();
        let proc_dir = std::path::PathBuf::from(format!("/proc/{pid}"));
        assert!(proc_dir.exists());

        if kind == 0 {
            let text = format!("{}x", "あ".repeat(1365));
            assert_eq!(text.len(), 4096);
            let send = change_for(
                device,
                &ready,
                Action::Send {
                    run_id: binding.run_id,
                    agent_id: actor,
                    text: text.clone(),
                },
            );
            assert_ne!(wire.change(&send).await, Receipt::Missing);
            assert_eq!(wire.complete(&send).await, Outcome::Sent);
            let expected = format!("\x1b[200~{text}\x1b[201~\r").into_bytes();
            tokio::time::timeout(Duration::from_secs(2), async {
                loop {
                    if std::fs::read(directory.join("input")).unwrap() == expected {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            let current = wire.state(device, State::Ready).await;
            let ticket = current.operation_id.unwrap();
            for invalid in [format!("{text}x"), "invalid\x1binput".to_string()] {
                let send = change_for(
                    device,
                    &current,
                    Action::Send {
                        run_id: binding.run_id,
                        agent_id: actor,
                        text: invalid,
                    },
                );
                let reply = wire.call("desktop_conversation_change", json!(send)).await;
                assert_eq!(reply["error"]["code"], "invalid_request");
                assert_eq!(std::fs::read(directory.join("input")).unwrap(), expected);
                assert_eq!(wire.get(device).await.operation_id, Some(ticket));
            }
        }

        let current = wire.state(device, State::Ready).await;
        let raw_before = std::fs::read(directory.join("input")).unwrap();
        let old_action = match kind {
            0 => Action::Start {
                engine: Engine::Codex,
            },
            1 => Action::Send {
                run_id: binding.run_id,
                agent_id: actor,
                text: "must not write".into(),
            },
            _ => Action::Stop {
                run_id: binding.run_id,
                agent_id: actor,
            },
        };
        let old_request = change_for(device, &current, old_action);
        let dest_tab = Uuid::new_v4();
        shared
            .panes
            .call(
                secret.clone(),
                Operation::Edit(Edit::MoveTerminalPane {
                    source: binding.pane_id,
                    workspace_id: fixture.workspace,
                    tab_id: None,
                    reserved_id: dest_tab,
                }),
            )
            .await
            .unwrap();

        let changed = wire.get(device).await;
        assert_eq!(changed.state, State::Changed);
        assert!(changed.operation_id.is_none());
        assert!(changed.binding.as_ref().unwrap().agent_id.is_none());
        let saved = std::fs::read(fixture.config.state_dir.join("session.json")).unwrap();
        let saved = sodashitsu_domain::SessionDocument::parse_storage(&saved).unwrap();
        let persisted = saved
            .desktop_bindings()
            .iter()
            .find(|entry| entry.device_id == device)
            .unwrap();
        assert_eq!(
            (
                persisted.workspace_id,
                persisted.tab_id,
                persisted.pane_id,
                persisted.run_id
            ),
            (
                binding.workspace_id,
                binding.tab_id,
                binding.pane_id,
                binding.run_id
            )
        );
        let target = saved
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| workspace.id == fixture.workspace)
            .unwrap();
        assert!(target.tabs.iter().any(
            |tab| tab.id == dest_tab && tab.panes.iter().any(|pane| pane.id == binding.pane_id)
        ));
        assert!(
            target
                .tabs
                .iter()
                .any(|tab| tab.panes.iter().any(|pane| pane.id == fixture.pane))
        );
        let workspace_count = saved.snapshot().workspaces.len();
        let status = shared
            .panes
            .call(secret.clone(), Operation::Status(binding.pane_id))
            .await
            .unwrap();
        assert_eq!(status["run_id"], binding.run_id.to_string());
        assert_ne!(wire.change(&old_request).await, Receipt::Missing);
        let outcome = wire.complete(&old_request).await;
        assert_eq!(
            outcome,
            if kind == 1 {
                Outcome::NotSent
            } else {
                Outcome::Failed
            }
        );
        assert!(proc_dir.exists());
        assert_eq!(std::fs::read(directory.join("input")).unwrap(), raw_before);
        let status = shared
            .panes
            .call(secret.clone(), Operation::Status(binding.pane_id))
            .await
            .unwrap();
        assert_eq!(status["run_id"], binding.run_id.to_string());
        let saved = std::fs::read(fixture.config.state_dir.join("session.json")).unwrap();
        let saved = sodashitsu_domain::SessionDocument::parse_storage(&saved).unwrap();
        assert_eq!(saved.snapshot().workspaces.len(), workspace_count);

        shared
            .panes
            .call(
                secret.clone(),
                Operation::Stop(
                    binding.pane_id,
                    binding.run_id,
                    lease.grant(&shared.auth).unwrap(),
                ),
            )
            .await
            .unwrap();
        let stopped = wire.state(device, State::Stopped).await;
        assert!(!proc_dir.exists());
        if kind == 2 {
            let restart = change_for(
                device,
                &stopped,
                Action::Start {
                    engine: Engine::Codex,
                },
            );
            assert_ne!(wire.change(&restart).await, Receipt::Missing);
            assert_eq!(wire.complete(&restart).await, Outcome::Started);
            let new_binding = wire.state(device, State::Ready).await.binding.unwrap();
            assert_ne!(new_binding.run_id, binding.run_id);
            assert_ne!(new_binding.pane_id, binding.pane_id);
        }
    }
    drop(wire);
    drop(lease);
    fixture.finish().await;
}
