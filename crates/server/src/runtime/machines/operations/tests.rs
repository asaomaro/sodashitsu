use super::*;
use crate::{
    auth::{Command, Reply},
    runtime::{
        auth_command,
        machines::{
            catalog::tests::Fixture as AuthFixture, scope::Registry,
            ssh::tests::Fixture as SshFixture,
        },
    },
};
use sodashitsu_machines::{RemoteDirectory, Status, Target};
fn id() -> Uuid {
    sodashitsu_domain::new_id().unwrap()
}
fn profile() -> Profile {
    Profile::new(
        id(),
        "private",
        Target::parse("fixture").unwrap(),
        RemoteDirectory::parse("/private state").unwrap(),
        false,
    )
    .unwrap()
}
struct Fixture {
    auth: AuthFixture,
    store: Arc<catalog::Store>,
    manager: manager::Handle,
    manager_owner: manager::Owner,
    scopes: super::super::scope::Owner,
    handle: Handle,
    owner: Owner,
    runtime: Uuid,
}
impl Fixture {
    async fn new(profiles: Vec<Profile>) -> Self {
        let auth = AuthFixture::new().await;
        let store = auth.store().await;
        if !profiles.is_empty() {
            let next = Catalog::new(id(), profiles).unwrap();
            let report = store
                .save(
                    auth.grant.clone(),
                    store.current().unwrap().revision(),
                    next,
                    Arc::new(|| Ok(())),
                )
                .unwrap()
                .wait()
                .await
                .unwrap();
            assert!(report.known && report.effect == TargetEffect::Replaced);
        }
        let runtime = id();
        let (scopes, scope_owner) = Registry::new(runtime, auth.clients.clone()).unwrap();
        let (manager, manager_owner) =
            manager::Handle::start_fixture(store.current().unwrap(), scopes, auth.clients.clone())
                .unwrap();
        let (handle, owner) = Handle::start(
            runtime,
            auth.clients.clone(),
            store.clone(),
            manager.clone(),
        )
        .unwrap();
        Self {
            auth,
            store,
            manager,
            manager_owner,
            scopes: scope_owner,
            handle,
            owner,
            runtime,
        }
    }
    fn request(&self, change: Change) -> ChangeRequest {
        ChangeRequest::new(
            OperationRef::new(self.runtime, id()).unwrap(),
            self.store.current().unwrap().revision(),
            change,
        )
        .unwrap()
    }
    async fn settled(&self, reference: OperationRef) -> Record {
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                let record = self.handle.observe(&self.auth.grant, reference).unwrap();
                if matches!(
                    record.status(),
                    Status::Succeeded | Status::Failed | Status::Cancelled | Status::Unknown
                ) {
                    return record;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap()
    }
    async fn finish(self) {
        assert!(self.owner.wait().await);
        assert!(self.manager_owner.wait().await);
        assert!(self.scopes.wait().await);
        self.auth.finish(self.store).await;
    }
}
#[tokio::test]
async fn actual_owner_native_rename_deduplicates_same_intent_and_preserves_profile_generation() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let epoch = f.manager.snapshot(p.id()).unwrap().epoch.generation();
    let request = f.request(Change::Rename {
        machine_id: p.id(),
        label: "renamed".into(),
    });
    let accepted = f
        .handle
        .submit(f.auth.grant.clone(), request.clone())
        .unwrap();
    let done = f.settled(accepted.reference()).await;
    assert_eq!(done.status(), Status::Succeeded);
    assert_eq!(done.save_effect(), SaveEffect::Replaced);
    let current = f.store.current().unwrap();
    assert_eq!(current.machines()[0].id(), p.id());
    assert_eq!(current.machines()[0].label(), "renamed");
    assert_eq!(
        f.manager.snapshot(p.id()).unwrap().epoch.generation(),
        epoch
    );
    assert_eq!(
        f.handle
            .submit(f.auth.grant.clone(), request.clone())
            .unwrap(),
        done
    );
    assert_eq!(f.store.current().unwrap().revision(), current.revision());
    let different = ChangeRequest::new(
        request.reference(),
        request.expected_revision(),
        Change::Rename {
            machine_id: p.id(),
            label: "different".into(),
        },
    )
    .unwrap();
    assert!(matches!(
        f.handle.submit(f.auth.grant.clone(), different),
        Err(Error::Conflict)
    ));
    assert_eq!(Record::parse(&done.encode().unwrap()).unwrap(), done);
    f.finish().await;
}
#[tokio::test]
async fn foreign_runtime_caller_and_old_boot_are_rejected_before_job_or_save_admission() {
    let f = Fixture::new(vec![]).await;
    let foreign = AuthFixture::new().await;
    let request = f.request(Change::Add {
        label: "new".into(),
        target: Target::parse("fixture").unwrap(),
        remote_state_dir: RemoteDirectory::parse("/private").unwrap(),
    });
    assert!(matches!(
        f.handle.submit(foreign.grant.clone(), request.clone()),
        Err(Error::Unauthorized)
    ));
    let old = ChangeRequest::new(
        OperationRef::new(id(), id()).unwrap(),
        request.expected_revision(),
        request.change().clone(),
    )
    .unwrap();
    assert!(matches!(
        f.handle.submit(f.auth.grant.clone(), old),
        Err(Error::Conflict)
    ));
    assert_eq!(f.handle.0.state.lock().unwrap().book.len(), 0);
    assert_eq!(f.handle.0.slots.available_permits(), 8);
    assert_eq!(f.store.in_flight(), 0);
    let store = foreign.store().await;
    foreign.finish(store).await;
    f.finish().await;
}
#[tokio::test]
async fn queued_explicit_cancel_owns_record_and_never_reaches_native_save() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let held = f.handle.0.serial.lock().await;
    let request = f.request(Change::Remove { machine_id: p.id() });
    let accepted = f.handle.submit(f.auth.grant.clone(), request).unwrap();
    f.handle
        .cancel(&f.auth.grant, accepted.reference())
        .unwrap();
    drop(held);
    let done = f.settled(accepted.reference()).await;
    assert_eq!(done.status(), Status::Cancelled);
    assert_eq!(done.save_effect(), SaveEffect::None);
    assert_eq!(f.store.current().unwrap().machines()[0], p);
    f.finish().await;
}
#[tokio::test]
async fn private_real_ssh_add_proves_before_save_then_adopts_same_actual_connection() {
    let f = Fixture::new(vec![]).await;
    let ssh = SshFixture::new("hold").await;
    let request = f.request(Change::Add {
        label: "new".into(),
        target: Target::parse("fixture").unwrap(),
        remote_state_dir: RemoteDirectory::parse("/private").unwrap(),
    });
    let accepted = f.handle.submit(f.auth.grant.clone(), request).unwrap();
    let machine = accepted.machine_id().unwrap();
    let p = Profile::new(
        machine,
        "new",
        Target::parse("fixture").unwrap(),
        RemoteDirectory::parse("/private").unwrap(),
        true,
    )
    .unwrap();
    f.manager.queue_fixture(machine, ssh.command(&p));
    let done = f.settled(accepted.reference()).await;
    assert_eq!(done.status(), Status::Succeeded);
    assert_eq!(done.save_effect(), SaveEffect::Replaced);
    tokio::time::timeout(Duration::from_secs(3), async {
        while !matches!(
            f.manager.snapshot(machine).unwrap().phase,
            manager::Phase::Online { .. }
        ) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        f.store.current().unwrap().machines(),
        std::slice::from_ref(&p)
    );
    assert_eq!(ssh.observed_directory(), "/private");
    f.finish().await;
    ssh.finish_if_used().await;
}
#[tokio::test]
async fn actual_failed_ssh_probe_never_saves_or_publishes_candidate() {
    let f = Fixture::new(vec![]).await;
    let ssh = SshFixture::new("eof").await;
    let before = f.store.current().unwrap();
    let request = f.request(Change::Add {
        label: "new".into(),
        target: Target::parse("fixture").unwrap(),
        remote_state_dir: RemoteDirectory::parse("/private").unwrap(),
    });
    let accepted = f.handle.submit(f.auth.grant.clone(), request).unwrap();
    let p = Profile::new(
        accepted.machine_id().unwrap(),
        "new",
        Target::parse("fixture").unwrap(),
        RemoteDirectory::parse("/private").unwrap(),
        true,
    )
    .unwrap();
    f.manager.queue_fixture(p.id(), ssh.command(&p));
    let done = f.settled(accepted.reference()).await;
    assert_eq!(done.status(), Status::Failed);
    assert_eq!(done.save_effect(), SaveEffect::None);
    assert_eq!(f.store.current().unwrap(), before);
    assert_eq!(f.manager.catalog().unwrap(), before);
    f.finish().await;
    ssh.finish_if_used().await;
}
async fn raw_settled(f: &Fixture, reference: OperationRef) -> Record {
    // Host-only test observation after logout/expiry, never a public grant.
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let record = f
                .handle
                .0
                .state
                .lock()
                .unwrap()
                .book
                .observe(&f.auth.grant.owner(), reference, 0)
                .unwrap();
            if matches!(
                record.status(),
                Status::Succeeded | Status::Failed | Status::Cancelled | Status::Unknown
            ) {
                return record;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap()
}
#[tokio::test]
async fn actual_other_login_cannot_observe_cancel_or_deduplicate_another_owners_operation() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let Reply::Login {
        session_id: Some(secret),
    } = auth_command(
        &f.auth.auth,
        Command::Login {
            token: f.auth.token.clone(),
        },
    )
    .await
    .unwrap()
    else {
        panic!("actual second login")
    };
    let other = CallerGrant::new(f.auth.auth.clone(), f.auth.clients.clone(), secret).unwrap();
    let held = f.handle.0.serial.lock().await;
    let request = f.request(Change::Rename {
        machine_id: p.id(),
        label: "renamed".into(),
    });
    let first = f
        .handle
        .submit(f.auth.grant.clone(), request.clone())
        .unwrap();
    assert!(f.handle.observe(&other, first.reference()).is_err());
    assert!(f.handle.cancel(&other, first.reference()).is_err());
    let second = f.handle.submit(other.clone(), request).unwrap();
    assert_eq!(second.status(), Status::Accepted);
    assert_eq!(f.handle.0.state.lock().unwrap().book.len(), 2);
    f.handle.cancel(&f.auth.grant, first.reference()).unwrap();
    f.handle.cancel(&other, second.reference()).unwrap();
    drop(held);
    f.finish().await;
}
#[tokio::test]
async fn eight_accepted_jobs_remain_owned_and_duplicates_do_not_need_an_extra_queue_slot() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let held = f.handle.0.serial.lock().await;
    let mut requests = vec![];
    for _ in 0..8 {
        let request = f.request(Change::Remove { machine_id: p.id() });
        f.handle
            .submit(f.auth.grant.clone(), request.clone())
            .unwrap();
        requests.push(request);
    }
    assert_eq!(f.handle.0.slots.available_permits(), 0);
    let old_boot = ChangeRequest::new(
        OperationRef::new(id(), id()).unwrap(),
        requests[0].expected_revision(),
        requests[0].change().clone(),
    )
    .unwrap();
    assert!(matches!(
        f.handle.submit(f.auth.grant.clone(), old_boot),
        Err(Error::Conflict)
    ));

    assert_eq!(
        f.handle
            .submit(f.auth.grant.clone(), requests[0].clone())
            .unwrap()
            .status(),
        Status::Accepted
    );
    assert!(matches!(
        f.handle.submit(
            f.auth.grant.clone(),
            f.request(Change::Remove { machine_id: p.id() })
        ),
        Err(Error::Busy)
    ));
    for request in requests {
        f.handle.cancel(&f.auth.grant, request.reference()).unwrap();
    }
    drop(held);
    f.finish().await;
}
#[tokio::test]
async fn logout_while_queued_rechecks_actual_caller_before_any_save() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let held = f.handle.0.serial.lock().await;
    let record = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Remove { machine_id: p.id() }),
        )
        .unwrap();
    auth_command(
        &f.auth.auth,
        Command::Logout {
            session_id: f.auth.grant.session(),
        },
    )
    .await
    .unwrap();
    drop(held);
    let done = raw_settled(&f, record.reference()).await;
    assert_eq!(done.status(), Status::Failed);
    assert_eq!(done.error(), Some(Failure::Unauthorized));
    assert_eq!(done.save_effect(), SaveEffect::None);
    assert_eq!(
        f.store.current().unwrap().machines(),
        std::slice::from_ref(&p)
    );
    assert!(matches!(
        f.handle.observe(&f.auth.grant, record.reference()),
        Err(Error::Unauthorized)
    ));
    f.finish().await;
}
#[tokio::test]
async fn logout_after_prepare_is_known_unsaved_and_does_not_publish_candidate() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let before = f.store.current().unwrap();
    let (prepared, release) = f.store.hold(catalog::Phase::Prepared);
    let record = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Rename {
                machine_id: p.id(),
                label: "renamed".into(),
            }),
        )
        .unwrap();
    prepared.await.unwrap();
    auth_command(
        &f.auth.auth,
        Command::Logout {
            session_id: f.auth.grant.session(),
        },
    )
    .await
    .unwrap();
    release.send(()).unwrap();
    let done = raw_settled(&f, record.reference()).await;
    assert_eq!(done.status(), Status::Failed);
    assert_eq!(done.save_effect(), SaveEffect::None);
    assert_eq!(f.store.current().unwrap(), before);
    assert_eq!(f.manager.catalog().unwrap(), before);
    f.finish().await;
}
#[tokio::test]
async fn actual_replaced_catalog_publishes_and_keeps_effect_even_after_caller_logout() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let epoch = f.manager.snapshot(p.id()).unwrap().epoch.generation();
    let (committed, release) = f.store.hold(catalog::Phase::Committed);
    let record = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Rename {
                machine_id: p.id(),
                label: "renamed".into(),
            }),
        )
        .unwrap();
    committed.await.unwrap();
    auth_command(
        &f.auth.auth,
        Command::Logout {
            session_id: f.auth.grant.session(),
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        f.handle.cancel(&f.auth.grant, record.reference()),
        Err(Error::Unauthorized)
    ));
    release.send(()).unwrap();
    let done = raw_settled(&f, record.reference()).await;
    assert_eq!(done.status(), Status::Succeeded);
    assert_eq!(done.save_effect(), SaveEffect::Replaced);
    assert_eq!(f.store.current().unwrap().machines()[0].label(), "renamed");
    assert_eq!(f.manager.catalog().unwrap(), f.store.current().unwrap());
    assert_eq!(
        f.manager.snapshot(p.id()).unwrap().epoch.generation(),
        epoch
    );
    f.finish().await;
}
#[tokio::test]
async fn queued_deadline_is_from_acceptance_and_expiry_never_reaches_storage() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let before = f.store.current().unwrap();
    let held = f.handle.0.serial.lock().await;
    let record = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Remove { machine_id: p.id() }),
        )
        .unwrap();
    // This minimal auth/storage fixture runs no PTY/SSH/real child. All setup IO
    // is settled before pausing, and the clock resumes before cleanup IO.
    tokio::time::pause();
    tokio::time::advance(LIFETIME + Duration::from_millis(2)).await;
    drop(held);
    while f.handle.0.slots.available_permits() != 8 {
        tokio::task::yield_now().await;
    }
    assert!(matches!(
        f.handle.observe(&f.auth.grant, record.reference()),
        Err(Error::Conflict)
    ));
    let done = f
        .handle
        .0
        .state
        .lock()
        .unwrap()
        .book
        .observe(&f.auth.grant.owner(), record.reference(), 0)
        .unwrap();
    assert_eq!(done.status(), Status::Failed);
    assert_eq!(done.error(), Some(Failure::Expired));
    assert_eq!(done.save_effect(), SaveEffect::None);
    assert_eq!(f.store.current().unwrap(), before);
    tokio::time::resume();
    f.finish().await;
}
#[tokio::test]
async fn checking_real_ssh_can_be_cancelled_and_is_reaped_before_cancelled_record_settles() {
    let f = Fixture::new(vec![]).await;
    let ssh = SshFixture::new("cancel").await;
    let before = f.store.current().unwrap();
    let request = f.request(Change::Add {
        label: "new".into(),
        target: Target::parse("fixture").unwrap(),
        remote_state_dir: RemoteDirectory::parse("/private").unwrap(),
    });
    let record = f.handle.submit(f.auth.grant.clone(), request).unwrap();
    let p = Profile::new(
        record.machine_id().unwrap(),
        "new",
        Target::parse("fixture").unwrap(),
        RemoteDirectory::parse("/private").unwrap(),
        true,
    )
    .unwrap();
    f.manager.queue_fixture(p.id(), ssh.command(&p));
    tokio::time::timeout(Duration::from_secs(3), async {
        while !ssh.connect_seen() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        f.handle
            .observe(&f.auth.grant, record.reference())
            .unwrap()
            .status(),
        Status::Checking
    );
    f.handle.cancel(&f.auth.grant, record.reference()).unwrap();
    let done = f.settled(record.reference()).await;
    assert_eq!(done.status(), Status::Cancelled);
    assert_eq!(done.save_effect(), SaveEffect::None);
    assert_eq!(f.store.current().unwrap(), before);
    f.finish().await;
    ssh.finish_if_used().await;
}
#[tokio::test]
async fn actual_enable_and_disable_preserve_id_but_replace_epoch_and_join_actual_ssh() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let ssh = SshFixture::new("hold").await;
    let old_epoch = f.manager.snapshot(p.id()).unwrap().epoch.generation();
    let enabled = Profile::new(
        p.id(),
        p.label(),
        p.target().clone(),
        p.remote_state_dir().clone(),
        true,
    )
    .unwrap();
    f.manager.queue_fixture(p.id(), ssh.command(&enabled));
    let record = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Enable { machine_id: p.id() }),
        )
        .unwrap();
    assert_eq!(
        f.settled(record.reference()).await.status(),
        Status::Succeeded
    );
    tokio::time::timeout(Duration::from_secs(3), async {
        while !matches!(
            f.manager.snapshot(p.id()).unwrap().phase,
            manager::Phase::Online { .. }
        ) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let epoch = f.manager.snapshot(p.id()).unwrap().epoch.generation();
    assert_ne!(epoch, old_epoch);
    let (_, live) = f.manager.online(p.id(), epoch).unwrap();
    let disabled = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Disable { machine_id: p.id() }),
        )
        .unwrap();
    let done = f.settled(disabled.reference()).await;
    assert_eq!(done.status(), Status::Succeeded);
    assert_eq!(done.save_effect(), SaveEffect::Replaced);
    assert!(live.is_closed() && live.drained().await);
    assert_eq!(
        f.store.current().unwrap().machines(),
        std::slice::from_ref(&p)
    );
    assert_ne!(
        f.manager.snapshot(p.id()).unwrap().epoch.generation(),
        epoch
    );
    f.finish().await;
    ssh.finish_if_used().await;
}
#[tokio::test]
async fn actual_failed_live_replacement_restores_old_catalog_and_epoch_after_probe_reap() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let first = SshFixture::new("hold").await;
    let failed = SshFixture::new("eof").await;
    let rollback = SshFixture::new("hold").await;
    let enabled = Profile::new(
        p.id(),
        p.label(),
        p.target().clone(),
        p.remote_state_dir().clone(),
        true,
    )
    .unwrap();
    f.manager.queue_fixture(p.id(), first.command(&enabled));
    let enable = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Enable { machine_id: p.id() }),
        )
        .unwrap();
    assert_eq!(
        f.settled(enable.reference()).await.status(),
        Status::Succeeded
    );
    tokio::time::timeout(Duration::from_secs(3), async {
        while !matches!(
            f.manager.snapshot(p.id()).unwrap().phase,
            manager::Phase::Online { .. }
        ) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let before = f.store.current().unwrap();
    let epoch = f.manager.snapshot(p.id()).unwrap().epoch.generation();
    let replacement = Profile::new(
        p.id(),
        p.label(),
        p.target().clone(),
        RemoteDirectory::parse("/replacement").unwrap(),
        true,
    )
    .unwrap();
    f.manager
        .queue_fixture(p.id(), failed.command(&replacement));
    f.manager.queue_fixture(p.id(), rollback.command(&enabled));
    let request = f.request(Change::Replace {
        machine_id: p.id(),
        label: p.label().into(),
        target: p.target().clone(),
        remote_state_dir: replacement.remote_state_dir().clone(),
    });
    let record = f.handle.submit(f.auth.grant.clone(), request).unwrap();
    let done = f.settled(record.reference()).await;
    assert_eq!(done.status(), Status::Failed);
    assert_eq!(done.save_effect(), SaveEffect::None);
    assert_eq!(f.store.current().unwrap(), before);
    tokio::time::timeout(Duration::from_secs(3), async {
        while !matches!(
            f.manager.snapshot(p.id()).unwrap().phase,
            manager::Phase::Online { .. }
        ) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        f.manager.snapshot(p.id()).unwrap().epoch.generation(),
        epoch
    );
    assert_eq!(rollback.observed_directory(), p.remote_state_dir().as_str());
    f.finish().await;
    first.finish_if_used().await;
    failed.finish_if_used().await;
    rollback.finish_if_used().await;
}
#[tokio::test]
async fn stale_expected_revision_is_rejected_before_any_probe_and_saving_cannot_be_cancelled() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let stale = f.request(Change::Enable { machine_id: p.id() });
    let (prepared, release) = f.store.hold(catalog::Phase::Prepared);
    let rename = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Rename {
                machine_id: p.id(),
                label: "renamed".into(),
            }),
        )
        .unwrap();
    prepared.await.unwrap();
    let saving = f.handle.observe(&f.auth.grant, rename.reference()).unwrap();
    assert_eq!(saving.status(), Status::Saving);
    assert!(!saving.cancel_allowed());
    assert!(matches!(
        f.handle.cancel(&f.auth.grant, rename.reference()),
        Err(Error::Conflict)
    ));
    release.send(()).unwrap();
    assert_eq!(
        f.settled(rename.reference()).await.status(),
        Status::Succeeded
    );
    let record = f.handle.submit(f.auth.grant.clone(), stale).unwrap();
    let done = f.settled(record.reference()).await;
    assert_eq!(done.status(), Status::Failed);
    assert_eq!(done.error(), Some(Failure::Changed));
    assert_eq!(done.save_effect(), SaveEffect::None);
    assert!(!f.store.current().unwrap().machines()[0].enabled());
    f.finish().await;
}
#[tokio::test]
async fn disabled_reconnect_fails_promptly_without_blocking_later_changes_or_sealing_manager() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let reconnect = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Reconnect { machine_id: p.id() }),
        )
        .unwrap();
    let done = f.settled(reconnect.reference()).await;
    assert_eq!(done.status(), Status::Failed);
    assert_eq!(done.save_effect(), SaveEffect::None);
    assert!(matches!(
        f.manager.snapshot(p.id()).unwrap().phase,
        manager::Phase::Disabled
    ));
    let rename = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Rename {
                machine_id: p.id(),
                label: "after reconnect".into(),
            }),
        )
        .unwrap();
    assert_eq!(
        f.settled(rename.reference()).await.status(),
        Status::Succeeded
    );
    f.finish().await;
}
#[tokio::test]
async fn cancelled_probe_with_actual_reap_ownership_loss_is_unknown_not_cancelled() {
    let f = Fixture::new(vec![]).await;
    let ssh = SshFixture::new("hold").await;
    let before = f.store.current().unwrap();
    let record = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Add {
                label: "new".into(),
                target: Target::parse("fixture").unwrap(),
                remote_state_dir: RemoteDirectory::parse("/private").unwrap(),
            }),
        )
        .unwrap();
    let p = Profile::new(
        record.machine_id().unwrap(),
        "new",
        Target::parse("fixture").unwrap(),
        RemoteDirectory::parse("/private").unwrap(),
        true,
    )
    .unwrap();
    f.manager.queue_fixture(p.id(), ssh.command(&p));
    let (entered, pid) = tokio::sync::oneshot::channel();
    let (release, gate) = tokio::sync::oneshot::channel();
    f.manager.registration_fixture(
        p.id(),
        super::super::ssh::RegistrationFault {
            entered,
            release: gate,
        },
    );
    let pid = pid.await.unwrap();
    f.handle.cancel(&f.auth.grant, record.reference()).unwrap();
    // Reap only this fixture's actual child after its owner's final group kill.
    // The retained fallback then observes real ECHILD; no reused PID is signalled.
    let status = nix::sys::wait::waitpid(nix::unistd::Pid::from_raw(pid as i32), None).unwrap();
    assert!(matches!(
        status,
        nix::sys::wait::WaitStatus::Signaled(..) | nix::sys::wait::WaitStatus::Exited(..)
    ));
    release.send(()).unwrap();
    let done = f.settled(record.reference()).await;
    let honest = done.status() == Status::Unknown
        && done.cleanup_incomplete()
        && done.error() == Some(Failure::CleanupIncomplete)
        && done.save_effect() == SaveEffect::None;
    assert_eq!(f.store.current().unwrap(), before);
    assert!(!f.owner.wait().await);
    assert!(!f.manager_owner.wait().await);
    assert!(f.scopes.wait().await);
    f.auth.finish(f.store).await;
    ssh.finish_if_used().await;
    assert!(
        honest,
        "actual cleanup uncertainty must take priority over requested cancellation"
    );
}
#[tokio::test]
async fn waiting_reconnect_releases_catalog_serial_so_disabling_another_profile_can_free_capacity()
{
    let mut peers = vec![];
    let mut profiles = vec![];
    for n in 0..5 {
        let ssh = SshFixture::new("hold").await;
        let p = Profile::new(
            id(),
            &format!("private-{n}"),
            Target::parse("fixture").unwrap(),
            RemoteDirectory::parse("/private").unwrap(),
            true,
        )
        .unwrap();
        peers.push(ssh);
        profiles.push(p);
    }
    let f = Fixture::new(profiles.clone()).await;
    for (p, ssh) in profiles.iter().zip(&peers) {
        f.manager.queue_fixture(p.id(), ssh.command(p));
    }
    tokio::time::timeout(Duration::from_secs(5), async {
        while profiles
            .iter()
            .filter(|p| {
                matches!(
                    f.manager.snapshot(p.id()).unwrap().phase,
                    manager::Phase::Online { .. }
                )
            })
            .count()
            != 4
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let waiting = profiles
        .iter()
        .find(|p| {
            matches!(
                f.manager.snapshot(p.id()).unwrap().phase,
                manager::Phase::Waiting
            )
        })
        .unwrap();
    let active = profiles
        .iter()
        .find(|p| {
            matches!(
                f.manager.snapshot(p.id()).unwrap().phase,
                manager::Phase::Online { .. }
            )
        })
        .unwrap();
    let reconnect = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Reconnect {
                machine_id: waiting.id(),
            }),
        )
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while f
            .handle
            .observe(&f.auth.grant, reconnect.reference())
            .unwrap()
            .status()
            != Status::Publishing
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let disable = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Disable {
                machine_id: active.id(),
            }),
        )
        .unwrap();
    assert_eq!(
        f.settled(disable.reference()).await.status(),
        Status::Succeeded
    );
    let done = f.settled(reconnect.reference()).await;
    assert_eq!(done.status(), Status::Succeeded);
    assert_eq!(done.save_effect(), SaveEffect::None);
    f.finish().await;
    for ssh in peers {
        ssh.finish_if_used().await;
    }
}
#[tokio::test]
async fn queued_logout_never_starts_an_ssh_probe_under_another_servers_authority() {
    let f = Fixture::new(vec![]).await;
    let ssh = SshFixture::new("eof").await;
    let held = f.handle.0.serial.lock().await;
    let record = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Add {
                label: "new".into(),
                target: Target::parse("fixture").unwrap(),
                remote_state_dir: RemoteDirectory::parse("/private").unwrap(),
            }),
        )
        .unwrap();
    let p = Profile::new(
        record.machine_id().unwrap(),
        "new",
        Target::parse("fixture").unwrap(),
        RemoteDirectory::parse("/private").unwrap(),
        true,
    )
    .unwrap();
    f.manager.queue_fixture(p.id(), ssh.command(&p));
    auth_command(
        &f.auth.auth,
        Command::Logout {
            session_id: f.auth.grant.session(),
        },
    )
    .await
    .unwrap();
    drop(held);
    let done = raw_settled(&f, record.reference()).await;
    let no_remote_contact = !ssh.connect_seen();
    f.finish().await;
    ssh.finish_if_used().await;
    assert_eq!(done.error(), Some(Failure::Unauthorized));
    assert_eq!(done.save_effect(), SaveEffect::None);
    assert!(
        no_remote_contact,
        "revoked caller must be rejected before SSH authority is used"
    );
}
#[tokio::test]
async fn stopped_operation_admission_does_not_spawn_a_queued_probe_even_while_auth_is_current() {
    let f = Fixture::new(vec![]).await;
    let ssh = SshFixture::new("hold").await;
    let held = f.handle.0.serial.lock().await;
    let record = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Add {
                label: "new".into(),
                target: Target::parse("fixture").unwrap(),
                remote_state_dir: RemoteDirectory::parse("/private").unwrap(),
            }),
        )
        .unwrap();
    let p = Profile::new(
        record.machine_id().unwrap(),
        "new",
        Target::parse("fixture").unwrap(),
        RemoteDirectory::parse("/private").unwrap(),
        true,
    )
    .unwrap();
    f.manager.queue_fixture(p.id(), ssh.command(&p));
    let (entered, mut spawned) = tokio::sync::oneshot::channel();
    let (release, gate) = tokio::sync::oneshot::channel();
    f.manager.registration_fixture(
        p.id(),
        super::super::ssh::RegistrationFault {
            entered,
            release: gate,
        },
    );
    f.owner.stop();
    drop(held);
    let mut release = Some(release);
    let mut started = false;
    let done = tokio::select! {
        record=raw_settled(&f,record.reference())=>record,
        pid=&mut spawned=>{started=pid.is_ok();let _=release.take().unwrap().send(());raw_settled(&f,record.reference()).await},
    };
    drop(release);
    f.finish().await;
    ssh.finish_if_used().await;
    assert_eq!(done.status(), Status::Failed);
    assert_eq!(done.save_effect(), SaveEffect::None);
    assert!(
        !started,
        "an accepted queued operation must check stop before starting any child"
    );
}

async fn cancel_while_retiring_old_child(notify: bool) {
    let initial = profile();
    let p = Profile::new(
        initial.id(),
        initial.label(),
        initial.target().clone(),
        initial.remote_state_dir().clone(),
        true,
    )
    .unwrap();
    let f = Fixture::new(vec![p.clone()]).await;
    let retiring = SshFixture::new("hold").await;
    let resumed = SshFixture::new("hold").await;
    let (entered, pid) = tokio::sync::oneshot::channel();
    let (release, gate) = tokio::sync::oneshot::channel();
    f.manager.registration_fixture(
        p.id(),
        super::super::ssh::RegistrationFault {
            entered,
            release: gate,
        },
    );
    f.manager.queue_fixture(p.id(), retiring.command(&p));
    f.manager.queue_fixture(p.id(), resumed.command(&p));
    let _retiring_pid = pid.await.unwrap();
    let before = f.store.current().unwrap();
    let accepted = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Replace {
                machine_id: p.id(),
                label: "replacement".into(),
                target: p.target().clone(),
                remote_state_dir: RemoteDirectory::parse("/different state").unwrap(),
            }),
        )
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        while !matches!(
            f.manager.snapshot(p.id()).unwrap().phase,
            manager::Phase::Pausing
        ) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    if notify {
        f.handle
            .cancel(&f.auth.grant, accepted.reference())
            .unwrap();
    } else {
        // Delay only notification, after the real Book accepted the cancellation.
        let inner = &f.handle.0;
        inner
            .state
            .lock()
            .unwrap()
            .book
            .request_cancel(&f.auth.grant.owner(), accepted.reference(), inner.now())
            .unwrap();
    }
    release.send(()).unwrap();
    let result = f.settled(accepted.reference()).await;
    let still_original = f.store.current().unwrap() == before;
    let came_online = tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            if matches!(
                f.manager.snapshot(p.id()).unwrap().phase,
                manager::Phase::Online { .. }
            ) {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .is_ok();
    let original_directory =
        resumed.connect_seen() && resumed.observed_directory() == p.remote_state_dir().as_str();
    f.finish().await;
    retiring.finish_if_used().await;
    resumed.finish_if_used().await;
    assert!(
        result.status() == Status::Cancelled && still_original && came_online && original_directory
    );
}

#[tokio::test]
async fn cancellation_while_retiring_old_child_does_not_spawn_the_replacement_probe() {
    cancel_while_retiring_old_child(true).await;
}

#[tokio::test]
async fn committed_cancellation_blocks_replacement_even_before_notification() {
    cancel_while_retiring_old_child(false).await;
}

async fn replace_disabled_with_reap_loss(unsafe_disk: bool) {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let ssh = SshFixture::new("hold").await;
    let (entered, pid) = tokio::sync::oneshot::channel();
    let (release, gate) = tokio::sync::oneshot::channel();
    f.manager.pause_reap_fixture(
        p.id(),
        super::super::ssh::RegistrationFault {
            entered,
            release: gate,
        },
    );
    f.manager.queue_fixture(p.id(), ssh.command(&p));
    let before = f.store.current().unwrap();
    let save_gate = unsafe_disk.then(|| f.store.hold(catalog::Phase::BeforeRead));
    let record = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Replace {
                machine_id: p.id(),
                label: "replacement".into(),
                target: p.target().clone(),
                remote_state_dir: RemoteDirectory::parse("/new private directory").unwrap(),
            }),
        )
        .unwrap();
    if let Some((entered, release)) = save_gate {
        entered.await.unwrap();
        std::fs::write(f.auth.path.join("machines.json"), b"{}").unwrap();
        release.send(()).unwrap();
    }
    let pid = tokio::time::timeout(Duration::from_secs(5), pid)
        .await
        .unwrap()
        .unwrap();
    let in_progress = f
        .handle
        .observe(&f.auth.grant, record.reference())
        .unwrap()
        .status();
    // The owned fixture pauses after its final signal, so only its own pinned
    // leader can be reaped here and the owner subsequently observes real ECHILD.
    nix::sys::wait::waitpid(nix::unistd::Pid::from_raw(pid as i32), None).unwrap();
    release.send(()).unwrap();
    let result = f.settled(record.reference()).await;
    let manager_catalog = f.manager.catalog().unwrap();
    let store_catalog = f.store.current();
    assert!(!f.owner.wait().await);
    assert!(!f.manager_owner.wait().await);
    assert!(f.scopes.wait().await);
    f.auth.finish(f.store).await;
    ssh.finish_if_used().await;
    assert!(result.status() == Status::Unknown && result.cleanup_incomplete());
    assert_eq!(result.error(), Some(Failure::CleanupIncomplete));
    if unsafe_disk {
        assert_eq!(in_progress, Status::Saving);
        assert_eq!(result.save_effect(), SaveEffect::None);
        assert_eq!(store_catalog, Err(Error::OutcomeUnknown));
        assert_eq!(manager_catalog, before);
    } else {
        assert_eq!(in_progress, Status::Publishing);
        assert_eq!(result.save_effect(), SaveEffect::Replaced);
        assert_eq!(manager_catalog, store_catalog.unwrap());
        assert_ne!(manager_catalog.revision(), before.revision());
        assert_eq!(manager_catalog.machines()[0].label(), "replacement");
        assert!(!manager_catalog.machines()[0].enabled());
    }
}

#[tokio::test]
async fn unsafe_catalog_receipt_waits_for_reap_and_includes_actual_cleanup_loss() {
    replace_disabled_with_reap_loss(true).await;
}

#[tokio::test]
async fn known_disabled_replacement_publishes_despite_actual_cleanup_loss() {
    replace_disabled_with_reap_loss(false).await;
}

#[tokio::test]
async fn unsafe_catalog_without_a_rename_is_unknown_after_successful_probe_reap() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let ssh = SshFixture::new("hold").await;
    f.manager.queue_fixture(p.id(), ssh.command(&p));
    let before = f.store.current().unwrap();
    let (entered, release) = f.store.hold(catalog::Phase::BeforeRead);
    let operation = f
        .handle
        .submit(
            f.auth.grant.clone(),
            f.request(Change::Replace {
                machine_id: p.id(),
                label: "replacement".into(),
                target: p.target().clone(),
                remote_state_dir: RemoteDirectory::parse("/new private directory").unwrap(),
            }),
        )
        .unwrap();
    entered.await.unwrap();
    std::fs::write(f.auth.path.join("machines.json"), b"{}").unwrap();
    release.send(()).unwrap();
    let result = f.settled(operation.reference()).await;
    let original = f.manager.catalog().unwrap() == before;
    assert!(f.owner.wait().await);
    assert!(!f.manager_owner.wait().await);
    assert!(f.scopes.wait().await);
    f.auth.finish(f.store).await;
    ssh.finish().await;
    assert!(original);
    assert_eq!(result.save_effect(), SaveEffect::None);
    assert_eq!(result.error(), Some(Failure::SaveUnknown));
    assert!(!result.cleanup_incomplete());
    assert_eq!(result.status(), Status::Unknown);
}

async fn operation_with_old_child_reap_loss(change: impl FnOnce(&Profile) -> Change, saved: bool) {
    let original = profile();
    let p = Profile::new(
        original.id(),
        original.label(),
        original.target().clone(),
        original.remote_state_dir().clone(),
        true,
    )
    .unwrap();
    let f = Fixture::new(vec![p.clone()]).await;
    let ssh = SshFixture::new("hold").await;
    let (entered, pid) = tokio::sync::oneshot::channel();
    let (release, gate) = tokio::sync::oneshot::channel();
    f.manager.pause_reap_fixture(
        p.id(),
        super::super::ssh::RegistrationFault {
            entered,
            release: gate,
        },
    );
    f.manager.queue_fixture(p.id(), ssh.command(&p));
    tokio::time::timeout(Duration::from_secs(4), async {
        while !matches!(
            f.manager.snapshot(p.id()).unwrap().phase,
            manager::Phase::Online { .. }
        ) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let before = f.store.current().unwrap();
    let request = f.request(change(&p));
    let expected = saved.then(|| {
        candidate(&before, request.change(), Some(p.id()))
            .unwrap()
            .0
    });
    let accepted = f.handle.submit(f.auth.grant.clone(), request).unwrap();
    let pid = tokio::time::timeout(Duration::from_secs(5), pid)
        .await
        .unwrap()
        .unwrap();
    let at_reap = f
        .handle
        .observe(&f.auth.grant, accepted.reference())
        .unwrap();
    nix::sys::wait::waitpid(nix::unistd::Pid::from_raw(pid as i32), None).unwrap();
    release.send(()).unwrap();
    let done = f.settled(accepted.reference()).await;
    let current = f.store.current().unwrap();
    let published = f.manager.catalog().unwrap();
    assert!(!f.manager_owner.wait().await);
    assert!(f.scopes.wait().await);
    let operations_complete = f.owner.wait().await;
    f.auth.finish(f.store).await;
    ssh.finish_if_used().await;
    assert!(matches!(
        at_reap.status(),
        Status::Checking | Status::Publishing
    ));
    assert_eq!(published, current);
    if saved {
        assert_ne!(current.revision(), before.revision());
        assert_eq!(current.machines(), expected.unwrap().machines());
        assert_eq!(done.save_effect(), SaveEffect::Replaced);
    } else {
        assert_eq!(current, before);
        assert_eq!(done.save_effect(), SaveEffect::None);
    }
    assert_eq!(done.status(), Status::Unknown);
    assert_eq!(done.error(), Some(Failure::CleanupIncomplete));
    assert!(done.cleanup_incomplete() && !operations_complete);
}

#[tokio::test]
async fn disable_publishes_new_revision_even_if_retiring_old_child_cannot_be_reaped() {
    operation_with_old_child_reap_loss(|p| Change::Disable { machine_id: p.id() }, true).await;
}

#[tokio::test]
async fn remove_publishes_new_revision_even_if_retiring_old_child_cannot_be_reaped() {
    operation_with_old_child_reap_loss(|p| Change::Remove { machine_id: p.id() }, true).await;
}

#[tokio::test]
async fn replace_receipt_reports_old_child_reap_loss_before_running_candidate() {
    operation_with_old_child_reap_loss(
        |p| Change::Replace {
            machine_id: p.id(),
            label: p.label().into(),
            target: p.target().clone(),
            remote_state_dir: RemoteDirectory::parse("/replacement state").unwrap(),
        },
        false,
    )
    .await;
}

#[tokio::test]
async fn reconnect_receipt_reports_reap_loss_of_the_original_worker() {
    operation_with_old_child_reap_loss(|p| Change::Reconnect { machine_id: p.id() }, false).await;
}

#[tokio::test]
async fn unsafe_store_blocks_fresh_machine_admission_even_before_manager_seal() {
    let p = profile();
    let f = Fixture::new(vec![p.clone()]).await;
    let before = f.store.current().unwrap();
    let next = Catalog::new(id(), before.machines().to_vec()).unwrap();
    let (at_read, release) = f.store.hold(catalog::Phase::BeforeRead);
    let mut save = f
        .store
        .save(
            f.auth.grant.clone(),
            before.revision(),
            next,
            Arc::new(|| Ok(())),
        )
        .unwrap();
    at_read.await.unwrap();
    std::fs::write(f.auth.path.join("machines.json"), b"{}").unwrap();
    release.send(()).unwrap();
    assert!(!save.wait().await.unwrap().known);
    assert!(f.manager.check_running().is_ok());
    let request = ChangeRequest::new(
        OperationRef::new(f.runtime, id()).unwrap(),
        before.revision(),
        Change::Rename {
            machine_id: p.id(),
            label: "forbidden by unknown disk".into(),
        },
    )
    .unwrap();
    let reference = request.reference();
    let denied = matches!(
        f.handle.submit(f.auth.grant.clone(), request),
        Err(Error::OutcomeUnknown)
    );
    let unseen = f.handle.observe(&f.auth.grant, reference).is_err();
    f.finish().await;
    assert!(denied && unseen);
}
