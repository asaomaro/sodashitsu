use super::*;
use crate::runtime::{http::AgentHttpFixture, machines::ssh::tests::Fixture as SshFixture};
use sodashitsu_machines::{RemoteDirectory, Target};
use std::collections::VecDeque;
fn id() -> Uuid {
    sodashitsu_domain::new_id().unwrap()
}
fn profile(enabled: bool) -> Profile {
    let id = id();
    Profile::new(
        id,
        &format!("private-{}", &id.to_string()[..8]),
        Target::parse("fixture").unwrap(),
        RemoteDirectory::parse("/状態 ' $(touch MUST_NOT_RUN)").unwrap(),
        enabled,
    )
    .unwrap()
}

fn rename(p: &Profile, name: &str, enabled: bool) -> Profile {
    Profile::new(
        p.id(),
        name,
        p.target().clone(),
        p.remote_state_dir().clone(),
        enabled,
    )
    .unwrap()
}
async fn phase(h: &Handle, id: Uuid, predicate: impl Fn(Phase) -> bool) -> Snapshot {
    tokio::time::timeout(Duration::from_secs(5), async {
        let cell = h.0.table.lock().unwrap().cells.get(&id).cloned().unwrap();
        let mut changed = cell.phase.subscribe();
        loop {
            let current = *changed.borrow_and_update();
            if predicate(current) {
                return h.snapshot(id).unwrap();
            }
            changed.changed().await.unwrap();
        }
    })
    .await
    .unwrap()
}
fn start(
    f: &AgentHttpFixture,
    catalog: Catalog,
    commands: BTreeMap<Uuid, VecDeque<std::process::Command>>,
) -> (Handle, Owner, super::super::scope::Owner) {
    let (scopes, scope_owner) = Registry::new(id(), f.server.shared.clients.clone()).unwrap();
    let (handle, owner) = Handle::build(
        catalog,
        scopes,
        f.server.shared.clients.clone(),
        Some(commands),
    )
    .unwrap();
    (handle, owner, scope_owner)
}
#[tokio::test]
async fn empty_and_disabled_profiles_do_not_spawn_ssh_or_install_idle_retry_work() {
    let f = AgentHttpFixture::new().await;
    for profiles in [vec![], vec![profile(false)]] {
        let catalog = Catalog::new(id(), profiles).unwrap();
        let (h, owner, scopes) = start(&f, catalog.clone(), BTreeMap::new());
        tokio::task::yield_now().await;
        assert_eq!(h.0.workers.available_permits(), 32);
        assert_eq!(h.0.pool.used(), (0, 0));
        for p in catalog.machines() {
            assert!(matches!(h.snapshot(p.id()).unwrap().phase, Phase::Disabled));
            assert!(
                h.online(p.id(), h.snapshot(p.id()).unwrap().epoch.generation())
                    .is_err()
            );
        }
        assert!(owner.wait().await);
        assert!(scopes.wait().await);
    }
    f.finish().await;
}
#[tokio::test]
async fn real_ssh_online_label_only_keeps_epoch_and_connection_then_disable_joins_actual_child() {
    let f = AgentHttpFixture::new().await;
    let ssh = SshFixture::new("hold").await;
    let p = profile(true);
    let catalog = Catalog::new(id(), vec![p.clone()]).unwrap();
    let commands = BTreeMap::from([(p.id(), VecDeque::from([ssh.command(&p)]))]);
    let (h, owner, scopes) = start(&f, catalog.clone(), commands);
    let online = phase(&h, p.id(), |s| matches!(s, Phase::Online { .. })).await;
    let (_, link) = h.online(p.id(), online.epoch.generation()).unwrap();
    let connection = link.info().connection;
    let Phase::Online { peer, .. } = online.phase else {
        panic!("online")
    };
    assert_eq!(peer, link.info().peer);
    assert!(matches!(h.online(p.id(), id()), Err(Error::Conflict)));
    let renamed = Catalog::new(id(), vec![rename(&p, "renamed", true)]).unwrap();
    h.publish(catalog.revision(), renamed.clone(), None)
        .unwrap()
        .wait()
        .await
        .unwrap();
    let same = h.snapshot(p.id()).unwrap();
    assert_eq!(same.profile.label(), "renamed");
    assert_eq!(same.epoch.generation(), online.epoch.generation());
    assert_eq!(
        h.online(p.id(), same.epoch.generation())
            .unwrap()
            .1
            .info()
            .connection,
        connection
    );
    let disabled = Catalog::new(id(), vec![rename(&p, "renamed", false)]).unwrap();
    h.publish(renamed.revision(), disabled, None)
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert!(link.is_closed());
    assert!(link.drained().await);
    assert_eq!(h.0.pool.used(), (0, 0));
    let now = h.snapshot(p.id()).unwrap();
    assert_ne!(now.epoch.generation(), online.epoch.generation());
    assert!(matches!(now.phase, Phase::Disabled));
    assert!(h.online(p.id(), online.epoch.generation()).is_err());
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    ssh.finish_if_used().await;
    f.finish().await;
}
#[tokio::test]
async fn real_ssh_manual_reconnect_reaps_old_child_and_preserves_profile_epoch() {
    let f = AgentHttpFixture::new().await;
    let first = SshFixture::new("hold").await;
    let second = SshFixture::new("hold").await;
    let p = profile(true);
    let catalog = Catalog::new(id(), vec![p.clone()]).unwrap();
    let commands = BTreeMap::from([(
        p.id(),
        VecDeque::from([first.command(&p), second.command(&p)]),
    )]);
    let (h, owner, scopes) = start(&f, catalog, commands);
    let online = phase(&h, p.id(), |s| matches!(s, Phase::Online { .. })).await;
    let (_, old) = h.online(p.id(), online.epoch.generation()).unwrap();
    h.reconnect(p.id(), online.epoch.generation()).unwrap();
    let next = phase(
        &h,
        p.id(),
        |s| matches!(s, Phase::Online { connection, .. } if connection != old.info().connection),
    )
    .await;
    assert_eq!(next.epoch.generation(), online.epoch.generation());
    assert!(old.is_closed() && old.drained().await);
    assert_eq!(h.0.pool.used(), (1, 0));
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    assert_eq!(h.0.pool.used(), (0, 0));
    first.finish_if_used().await;
    second.finish_if_used().await;
    f.finish().await;
}
#[tokio::test]
async fn private_real_ssh_budget_keeps_fifth_profile_waiting_and_shutdown_joins_all_slots() {
    let f = AgentHttpFixture::new().await;
    let mut fixtures = vec![];
    let mut profiles = vec![];
    let mut commands = BTreeMap::new();
    for _ in 0..5 {
        let ssh = SshFixture::new("hold").await;
        let p = profile(true);
        commands.insert(p.id(), VecDeque::from([ssh.command(&p)]));
        fixtures.push(ssh);
        profiles.push(p);
    }
    let (h, owner, scopes) = start(&f, Catalog::new(id(), profiles.clone()).unwrap(), commands);
    tokio::time::timeout(Duration::from_secs(6), async {
        while profiles
            .iter()
            .filter(|p| matches!(h.snapshot(p.id()).unwrap().phase, Phase::Online { .. }))
            .count()
            != 4
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let online = profiles
        .iter()
        .filter(|p| matches!(h.snapshot(p.id()).unwrap().phase, Phase::Online { .. }))
        .count();
    assert_eq!(online, 4);
    assert_eq!(
        profiles
            .iter()
            .filter(|p| matches!(h.snapshot(p.id()).unwrap().phase, Phase::Waiting))
            .count(),
        1
    );
    assert_eq!(h.0.pool.used(), (4, 0));
    assert!(h.reserve_probe().is_err());
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    assert_eq!(h.0.pool.used(), (0, 0));
    for ssh in fixtures {
        ssh.finish_if_used().await;
    }
    f.finish().await;
}
#[test]
fn retry_is_one_to_sixty_seconds_and_only_sixty_healthy_seconds_reset_it() {
    let mut backoff = Backoff(1);
    let delays: Vec<_> = (0..9).map(|_| backoff.next().as_secs()).collect();
    assert_eq!(delays, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
    backoff.healthy(Duration::from_secs(59));
    assert_eq!(backoff.next().as_secs(), 60);
    backoff.healthy(Duration::from_secs(60));
    assert_eq!(backoff.next().as_secs(), 1);
    assert_eq!(backoff.next().as_secs(), 2);
}
#[tokio::test]
async fn stopping_an_unproven_connection_reaps_it_before_disabled_generation_is_published() {
    let f = AgentHttpFixture::new().await;
    let ssh = SshFixture::new("cancel").await;
    let p = profile(true);
    let catalog = Catalog::new(id(), vec![p.clone()]).unwrap();
    let commands = BTreeMap::from([(p.id(), VecDeque::from([ssh.command(&p)]))]);
    let (h, owner, scopes) = start(&f, catalog.clone(), commands);
    let connecting = phase(&h, p.id(), |s| matches!(s, Phase::Connecting)).await;
    let disabled = Catalog::new(id(), vec![rename(&p, "disabled", false)]).unwrap();
    h.publish(catalog.revision(), disabled, None)
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert_eq!(h.0.pool.used(), (0, 0));
    assert!(matches!(h.snapshot(p.id()).unwrap().phase, Phase::Disabled));
    assert_ne!(
        h.snapshot(p.id()).unwrap().epoch.generation(),
        connecting.epoch.generation()
    );
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    ssh.finish_if_used().await;
    f.finish().await;
}
#[tokio::test]
async fn two_private_unproven_ssh_handshakes_bound_actual_child_starts() {
    let f = AgentHttpFixture::new().await;
    let mut fixtures = vec![];
    let mut profiles = vec![];
    let mut commands = BTreeMap::new();
    for _ in 0..5 {
        let ssh = SshFixture::new("cancel").await;
        let p = profile(true);
        commands.insert(p.id(), VecDeque::from([ssh.command(&p)]));
        fixtures.push(ssh);
        profiles.push(p);
    }
    let (h, owner, scopes) = start(&f, Catalog::new(id(), profiles.clone()).unwrap(), commands);
    tokio::time::timeout(Duration::from_secs(5), async {
        while fixtures.iter().filter(|f| f.connect_seen()).count() < 2 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    // These peers intentionally never send Hello; a third start cannot be
    // excused as an already established child returning its connecting slot.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let actual_started = fixtures.iter().filter(|f| f.connect_seen()).count();
    let connecting = profiles
        .iter()
        .filter(|p| matches!(h.snapshot(p.id()).unwrap().phase, Phase::Connecting))
        .count();
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    assert_eq!(h.0.pool.used(), (0, 0));
    for ssh in fixtures {
        ssh.finish_if_used().await;
    }
    f.finish().await;
    assert_eq!(actual_started, 2);
    assert_eq!(connecting, 2);
}
#[tokio::test]
async fn failed_real_probe_reaps_before_backoff_and_automatic_retry_reuses_the_same_epoch() {
    let f = AgentHttpFixture::new().await;
    let first = SshFixture::new("eof").await;
    let second = SshFixture::new("hold").await;
    let p = profile(true);
    let catalog = Catalog::new(id(), vec![p.clone()]).unwrap();
    let commands = BTreeMap::from([(
        p.id(),
        VecDeque::from([first.command(&p), second.command(&p)]),
    )]);
    let (h, owner, scopes) = start(&f, catalog, commands);
    let failed = phase(&h, p.id(), |s| matches!(s, Phase::Backoff { .. })).await;
    let Phase::Backoff { until, .. } = failed.phase else {
        unreachable!()
    };
    assert_eq!(h.0.pool.used(), (0, 0));
    assert!(until > Instant::now());
    assert!(until.saturating_duration_since(Instant::now()) <= Duration::from_secs(1));
    let online = phase(&h, p.id(), |s| matches!(s, Phase::Online { .. })).await;
    assert_eq!(online.epoch.generation(), failed.epoch.generation());
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    first.finish_if_used().await;
    second.finish_if_used().await;
    f.finish().await;
}
#[tokio::test]
async fn owned_publication_survives_observer_drop_and_old_boot_revision_is_not_adopted() {
    let f = AgentHttpFixture::new().await;
    let p = profile(false);
    let catalog = Catalog::new(id(), vec![p.clone()]).unwrap();
    let (h, owner, scopes) = start(&f, catalog.clone(), BTreeMap::new());
    let changed = Catalog::new(id(), vec![rename(&p, "renamed", false)]).unwrap();
    drop(
        h.publish(catalog.revision(), changed.clone(), None)
            .unwrap(),
    );
    tokio::time::timeout(Duration::from_secs(2), async {
        while h.catalog().unwrap().revision() != changed.revision() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(h.catalog().unwrap(), changed);
    assert!(
        h.publish(
            catalog.revision(),
            Catalog::new(id(), vec![]).unwrap(),
            None
        )
        .unwrap()
        .wait()
        .await
        .is_err()
    );
    assert!(!owner.wait().await);
    assert!(scopes.wait().await);
    f.finish().await;
}
#[tokio::test]
async fn suspension_waits_for_actual_old_child_then_explicit_abort_restores_same_generation() {
    let f = AgentHttpFixture::new().await;
    let first = SshFixture::new("hold").await;
    let second = SshFixture::new("hold").await;
    let p = profile(true);
    let catalog = Catalog::new(id(), vec![p.clone()]).unwrap();
    let commands = BTreeMap::from([(
        p.id(),
        VecDeque::from([first.command(&p), second.command(&p)]),
    )]);
    let (h, owner, scopes) = start(&f, catalog, commands);
    let online = phase(&h, p.id(), |s| matches!(s, Phase::Online { .. })).await;
    let (_, old) = h.online(p.id(), online.epoch.generation()).unwrap();
    let suspension = h.suspend(p.id(), online.epoch.generation()).await.unwrap();
    assert!(old.is_closed() && old.drained().await);
    assert_eq!(h.0.pool.used(), (0, 0));
    assert!(matches!(h.snapshot(p.id()).unwrap().phase, Phase::Paused));
    assert!(matches!(
        h.online(p.id(), online.epoch.generation()),
        Err(Error::Unavailable)
    ));
    assert!(matches!(
        h.reconnect(p.id(), online.epoch.generation()),
        Err(Error::Busy)
    ));
    let probe_budget = h.reserve_probe().unwrap();
    assert_eq!(h.0.pool.used(), (1, 1));
    drop(probe_budget);
    suspension.abort();
    let next = phase(&h, p.id(), |s| matches!(s, Phase::Online { .. })).await;
    assert_eq!(next.epoch.generation(), online.epoch.generation());
    assert_ne!(
        h.online(p.id(), next.epoch.generation())
            .unwrap()
            .1
            .info()
            .connection,
        old.info().connection
    );
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    first.finish_if_used().await;
    second.finish_if_used().await;
    f.finish().await;
}
#[tokio::test]
async fn eight_owned_publications_keep_their_budget_after_observers_drop_and_stop_closes_admission()
{
    let f = AgentHttpFixture::new().await;
    let catalog = Catalog::new(id(), vec![]).unwrap();
    let (h, owner, scopes) = start(&f, catalog.clone(), BTreeMap::new());
    let held = h.0.serial.lock().await;
    for _ in 0..8 {
        drop(
            h.publish(catalog.revision(), catalog.clone(), None)
                .unwrap(),
        );
    }
    assert_eq!(h.0.changes.available_permits(), 0);
    assert!(matches!(
        h.publish(catalog.revision(), catalog.clone(), None),
        Err(Error::Busy)
    ));
    owner.stop();
    drop(held);
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    assert_eq!(h.0.changes.available_permits(), 8);
    assert!(matches!(
        h.publish(catalog.revision(), catalog, None),
        Err(Error::Closed)
    ));
    f.finish().await;
}
#[tokio::test]
async fn abandoned_suspension_seals_machine_admission_instead_of_racing_unjoined_probe_cleanup() {
    let f = AgentHttpFixture::new().await;
    let p = profile(false);
    let catalog = Catalog::new(id(), vec![p.clone()]).unwrap();
    let (h, owner, scopes) = start(&f, catalog.clone(), BTreeMap::new());
    let epoch = h.snapshot(p.id()).unwrap().epoch;
    let held = h.suspend(p.id(), epoch.generation()).await.unwrap();
    drop(held);
    assert!(h.online(p.id(), epoch.generation()).is_err());
    assert!(h.reserve_probe().is_err());
    assert!(matches!(
        h.publish(catalog.revision(), catalog, None),
        Err(Error::Closed)
    ));
    assert!(!owner.wait().await);
    assert!(scopes.wait().await);
    f.finish().await;
}
#[tokio::test]
async fn changed_remote_directory_retires_old_generation_and_actual_child_before_new_connection() {
    let f = AgentHttpFixture::new().await;
    let first = SshFixture::new("hold").await;
    let second = SshFixture::new("hold").await;
    let p = profile(true);
    let replacement = Profile::new(
        p.id(),
        p.label(),
        p.target().clone(),
        RemoteDirectory::parse("/別の状態 ' $ (inert)").unwrap(),
        true,
    )
    .unwrap();
    let catalog = Catalog::new(id(), vec![p.clone()]).unwrap();
    let commands = BTreeMap::from([(
        p.id(),
        VecDeque::from([first.command(&p), second.command(&replacement)]),
    )]);
    let (h, owner, scopes) = start(&f, catalog.clone(), commands);
    let old = phase(&h, p.id(), |s| matches!(s, Phase::Online { .. })).await;
    let (_, link) = h.online(p.id(), old.epoch.generation()).unwrap();
    h.publish(
        catalog.revision(),
        Catalog::new(id(), vec![replacement]).unwrap(),
        None,
    )
    .unwrap()
    .wait()
    .await
    .unwrap();
    let new = phase(&h, p.id(), |s| matches!(s, Phase::Online { .. })).await;
    assert_ne!(new.epoch.generation(), old.epoch.generation());
    assert!(old.epoch.check().is_err());
    assert!(matches!(
        h.online(p.id(), old.epoch.generation()),
        Err(Error::Conflict)
    ));
    assert!(link.is_closed() && link.drained().await);
    assert_eq!(h.0.pool.used(), (1, 0));
    assert_eq!(second.observed_directory(), "/別の状態 ' $ (inert)");
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    first.finish_if_used().await;
    second.finish_if_used().await;
    f.finish().await;
}
#[tokio::test]
async fn accepted_known_catalog_publication_settles_during_stop_without_starting_new_ssh() {
    let f = AgentHttpFixture::new().await;
    let catalog = Catalog::new(id(), vec![]).unwrap();
    let (h, owner, scopes) = start(&f, catalog.clone(), BTreeMap::new());
    let serial = h.0.serial.lock().await;
    let changed = Catalog::new(id(), vec![profile(true)]).unwrap();
    let ticket = h
        .publish(catalog.revision(), changed.clone(), None)
        .unwrap();
    owner.stop();
    drop(serial);
    ticket.wait().await.unwrap();
    assert_eq!(h.catalog().unwrap(), changed);
    assert_eq!(h.0.pool.used(), (0, 0));
    assert_eq!(h.0.workers.available_permits(), 32);
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    f.finish().await;
}
#[tokio::test]
async fn pre_reserved_known_publication_can_settle_after_stop_seals_new_admission() {
    let f = AgentHttpFixture::new().await;
    let catalog = Catalog::new(id(), vec![]).unwrap();
    let (h, owner, scopes) = start(&f, catalog.clone(), BTreeMap::new());
    let publication = h.reserve_publication().unwrap();
    owner.0.stop(true);
    assert!(matches!(h.reserve_publication(), Err(Error::Closed)));
    let changed = Catalog::new(id(), vec![profile(false)]).unwrap();
    publication
        .publish(catalog.revision(), changed.clone(), None)
        .wait()
        .await
        .unwrap();
    assert_eq!(h.catalog().unwrap(), changed);
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    f.finish().await;
}
#[tokio::test]
async fn registration_failure_keeps_profile_owned_until_actual_spawned_pid_is_reaped() {
    use std::{future::Future, task::Poll};
    let f = AgentHttpFixture::new().await;
    let ssh = SshFixture::new("hold").await;
    let p = profile(true);
    let catalog = Catalog::new(id(), vec![p.clone()]).unwrap();
    let commands = BTreeMap::from([(p.id(), VecDeque::from([ssh.command(&p)]))]);
    let (h, owner, scopes) = start(&f, catalog.clone(), commands);
    let (entered, spawned) = oneshot::channel();
    let (release, held) = oneshot::channel();
    h.0.registration.lock().unwrap().insert(
        p.id(),
        ssh::RegistrationFault {
            entered,
            release: held,
        },
    );
    let pid = spawned.await.unwrap();
    // Actual unreaped leader; the hook controls only its final reap, not PID creation.
    let pinned = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid as i32), None).is_ok();
    let disabled = Catalog::new(id(), vec![rename(&p, "disabled", false)]).unwrap();
    let mut publication = Box::pin(
        h.publish(catalog.revision(), disabled, None)
            .unwrap()
            .wait(),
    );
    let initially_pending =
        std::future::poll_fn(|cx| Poll::Ready(publication.as_mut().poll(cx).is_pending())).await;
    for _ in 0..64 {
        tokio::task::yield_now().await;
    }
    let retained = h.0.workers.available_permits() == 31 && h.0.pool.used().0 == 1;
    release.send(()).unwrap();
    publication.await.unwrap();
    assert_eq!(h.0.pool.used(), (0, 0));
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    ssh.finish_if_used().await;
    f.finish().await;
    assert!(
        pinned && initially_pending && retained,
        "registration failure must stay owned through actual PID reap before disable or retry"
    );
}
#[tokio::test]
async fn shutdown_retains_external_probe_reservation_until_its_actual_owner_releases_it() {
    use std::{future::Future, task::Poll};
    let f = AgentHttpFixture::new().await;
    let (h, owner, scopes) = start(&f, Catalog::new(id(), vec![]).unwrap(), BTreeMap::new());
    let probe = h.reserve_probe().unwrap();
    let mut wait = Box::pin(owner.wait());
    let held = std::future::poll_fn(|cx| Poll::Ready(wait.as_mut().poll(cx).is_pending())).await;
    drop(wait);
    drop(probe);
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    assert_eq!(h.0.pool.used(), (0, 0));
    f.finish().await;
    assert!(
        held,
        "drain must retain the actual global reservation, including fallback cleanup"
    );
}

#[tokio::test]
async fn published_worker_end_is_not_overwritten_before_its_reap_result_arrives() {
    let cell = Cell::new(&profile(true), watch::channel(()).0).unwrap();
    cell.phase.send_replace(Phase::Stopped);
    cell.pause();
    cell.stop();
    assert!(matches!(*cell.phase.borrow(), Phase::Stopped));
    cell.done.send_replace(Some(false));
    let result = Reconnect {
        cell,
        previous: None,
        previous_flight: None,
    }
    .wait(Instant::now())
    .await;
    assert_eq!(result, Err(Error::ShutdownIncomplete));
}

async fn reconnect_waits_for_connecting_child_ownership(overlap_suspend: bool) {
    use std::{future::Future, task::Poll};

    let f = AgentHttpFixture::new().await;
    let ssh = SshFixture::new("hold").await;
    let p = profile(true);
    let catalog = Catalog::new(id(), vec![p.clone()]).unwrap();
    let commands = BTreeMap::from([(p.id(), VecDeque::from([ssh.command(&p)]))]);
    let (h, owner, scopes) = start(&f, catalog, commands);
    let (entered, pid) = oneshot::channel();
    let (release, gate) = oneshot::channel();
    h.registration_fixture(
        p.id(),
        ssh::RegistrationFault {
            entered,
            release: gate,
        },
    );
    let pid = pid.await.unwrap();
    let snapshot = h.snapshot(p.id()).unwrap();
    assert!(matches!(snapshot.phase, Phase::Connecting));
    let attempt = h.reconnect(p.id(), snapshot.epoch.generation()).unwrap();
    let mut suspend =
        overlap_suspend.then(|| Box::pin(h.suspend(p.id(), snapshot.epoch.generation())));
    if let Some(suspend) = suspend.as_mut() {
        std::future::poll_fn(|cx| Poll::Ready(suspend.as_mut().poll(cx).is_pending())).await;
        assert!(matches!(h.snapshot(p.id()).unwrap().phase, Phase::Pausing));
    }
    let mut waiting = Box::pin(attempt.wait(Instant::now()));
    let observed = tokio::time::timeout(Duration::from_millis(80), &mut waiting).await;
    let pending = observed.is_err();
    // The child belongs to this test and is held after its final group signal.
    nix::sys::wait::waitpid(nix::unistd::Pid::from_raw(pid as i32), None).unwrap();
    release.send(()).unwrap();
    let receipt = match observed {
        Err(_) => waiting.await,
        Ok(result) => result,
    };
    let suspended_incomplete = match suspend {
        Some(suspend) => matches!(suspend.await, Err(Error::ShutdownIncomplete)),
        None => true,
    };
    assert!(!owner.wait().await);
    assert!(scopes.wait().await);
    ssh.finish_if_used().await;
    f.finish().await;
    assert!(pending && suspended_incomplete);
    assert_eq!(receipt, Err(Error::ShutdownIncomplete));
}

#[tokio::test]
async fn reconnect_deadline_cannot_hide_actual_reap_loss_during_connect() {
    reconnect_waits_for_connecting_child_ownership(false).await;
}

#[tokio::test]
async fn reconnect_keeps_prior_child_when_another_operation_pauses_the_worker() {
    reconnect_waits_for_connecting_child_ownership(true).await;
}

async fn proof_handoff_retires_stale_transport(initially_pause: bool) {
    use std::{future::Future, task::Poll};

    let f = AgentHttpFixture::new().await;
    let prior = SshFixture::new("hold").await;
    let next = SshFixture::new("hold").await;
    let p = profile(true);
    let catalog = Catalog::new(id(), vec![]).unwrap();
    let commands = BTreeMap::from([(
        p.id(),
        VecDeque::from([prior.command(&p), next.command(&p)]),
    )]);
    let (h, owner, scopes) = start(&f, catalog.clone(), commands);
    let (at_reap, mut actual_child) = oneshot::channel();
    let (reap_now, reap_gate) = oneshot::channel();
    h.pause_reap_fixture(
        p.id(),
        ssh::RegistrationFault {
            entered: at_reap,
            release: reap_gate,
        },
    );
    let (_cancel, cancel) = watch::channel(false);
    let proof = h.probe(&p, None, cancel, || Ok(())).await.unwrap();
    let old = proof.handle.clone();
    let (entered, wait) = oneshot::channel();
    let (release, gate) = oneshot::channel();
    *h.0.proof_start.lock().unwrap() = Some((entered, gate));
    let updated = Catalog::new(id(), vec![p.clone()]).unwrap();
    h.publish(catalog.revision(), updated, Some(proof))
        .unwrap()
        .wait()
        .await
        .unwrap();
    wait.await.unwrap();
    let visible_with_proof = h.0.table.lock().unwrap().cells[&p.id()]
        .flight
        .lock()
        .unwrap()
        .is_some();
    let generation = h.snapshot(p.id()).unwrap().epoch.generation();
    let correct = if initially_pause {
        let mut suspended = Box::pin(h.suspend(p.id(), generation));
        let paused_pending =
            std::future::poll_fn(|cx| Poll::Ready(suspended.as_mut().poll(cx).is_pending())).await;
        release.send(()).unwrap();
        let reached_reap = await_handoff_reap(&mut actual_child, &owner).await;
        let held = h.0.pool.used().0 == 1 && !next.connect_seen();
        let observed = tokio::time::timeout(Duration::from_millis(80), &mut suspended).await;
        let waited = observed.is_err();
        reap_now.send(()).unwrap();
        let outcome = match observed {
            Err(_) => suspended.await,
            Ok(result) => result,
        };
        let settled = match outcome {
            Ok(suspension) => {
                let settled = old.is_closed() && h.0.pool.used().0 == 0;
                suspension.abort();
                settled
            }
            Err(_) => false,
        };
        paused_pending && reached_reap && held && waited && settled
    } else {
        let ticket = h.reconnect(p.id(), generation).unwrap();
        release.send(()).unwrap();
        let reached_reap = await_handoff_reap(&mut actual_child, &owner).await;
        let held = h.0.pool.used().0 == 1 && !next.connect_seen();
        let mut waiting = Box::pin(ticket.wait(Instant::now() + Duration::from_secs(4)));
        let observed = tokio::time::timeout(Duration::from_millis(80), &mut waiting).await;
        let waited = observed.is_err();
        reap_now.send(()).unwrap();
        let acknowledged = match observed {
            Err(_) => waiting.await,
            Ok(result) => result,
        };
        reached_reap
            && held
            && waited
            && acknowledged.is_ok()
            && old.is_closed()
            && h.online(p.id(), generation)
                .is_ok_and(|(_, link)| link.info().connection != old.info().connection)
    };
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    prior.finish_if_used().await;
    next.finish_if_used().await;
    f.finish().await;
    assert!(visible_with_proof && correct);
}

async fn await_handoff_reap(actual_child: &mut oneshot::Receiver<u32>, owner: &Owner) -> bool {
    if tokio::time::timeout(Duration::from_millis(1200), &mut *actual_child)
        .await
        .is_ok()
    {
        return true;
    }
    // Ensure a negative variant also terminates the real child before returning.
    owner.stop();
    tokio::time::timeout(Duration::from_secs(3), actual_child)
        .await
        .unwrap()
        .unwrap();
    false
}

#[tokio::test]
async fn reconnect_before_first_worker_poll_retires_the_handed_off_actual_ssh() {
    proof_handoff_retires_stale_transport(false).await;
}

#[tokio::test]
async fn suspend_before_first_worker_poll_waits_for_the_handed_off_actual_ssh() {
    proof_handoff_retires_stale_transport(true).await;
}

#[tokio::test]
async fn online_never_returns_a_physical_handle_for_another_connection_or_peer() {
    let f = AgentHttpFixture::new().await;
    let first = SshFixture::new("hold").await;
    let second = SshFixture::new("hold").await;
    let one = profile(true);
    let two = profile(true);
    let catalogue = Catalog::new(id(), vec![one.clone(), two.clone()]).unwrap();
    let commands = BTreeMap::from([
        (one.id(), VecDeque::from([first.command(&one)])),
        (two.id(), VecDeque::from([second.command(&two)])),
    ]);
    let (h, owner, scopes) = start(&f, catalogue, commands);
    let one_live = phase(&h, one.id(), |state| matches!(state, Phase::Online { .. })).await;
    let two_live = phase(&h, two.id(), |state| matches!(state, Phase::Online { .. })).await;
    let one_epoch = one_live.epoch.generation();
    let original = h.online(one.id(), one_epoch).unwrap().1;
    let next = h.online(two.id(), two_live.epoch.generation()).unwrap().1;
    let cell = h.0.table.lock().unwrap().cells[&one.id()].clone();
    *cell.current.lock().unwrap() = Some(next.clone());
    cell.phase.send_replace(Phase::Online {
        connection: original.info().connection,
        peer: next.info().peer,
    });
    let wrong_connection = matches!(h.online(one.id(), one_epoch), Err(Error::Unavailable));
    cell.phase.send_replace(Phase::Online {
        connection: next.info().connection,
        peer: original.info().peer,
    });
    let wrong_peer = matches!(h.online(one.id(), one_epoch), Err(Error::Unavailable));
    *cell.current.lock().unwrap() = Some(original);
    cell.phase.send_replace(one_live.phase);
    let correct = h.online(one.id(), one_epoch).is_ok();
    assert!(owner.wait().await);
    assert!(scopes.wait().await);
    first.finish_if_used().await;
    second.finish_if_used().await;
    f.finish().await;
    assert!(wrong_connection && wrong_peer && correct);
}
