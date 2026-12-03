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
