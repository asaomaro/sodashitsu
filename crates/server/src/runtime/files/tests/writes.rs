use super::core::{Effect, ErrorCode, SaveRequest, State, Text};
use super::*;
impl Fixture {
    async fn document(&self) -> Id {
        let scope = self.scope().await;
        *self
            .broker
            .read(self.caller(), Self::read_request(*scope.scope_id()))
            .await
            .unwrap()
            .document_id()
    }
    fn save(&self, id: Id, text: &str) -> WriteStatus {
        self.broker
            .save(
                self.caller(),
                SaveRequest::new(id, Text::parse(text).unwrap()).unwrap(),
            )
            .unwrap()
    }
    fn receipt(&self, id: Id) -> WriteStatus {
        self.broker
            .status(&self.caller(), StatusRequest::new(id).unwrap())
            .unwrap()
    }
    async fn terminal(&self, id: Id) -> WriteStatus {
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let status = self.receipt(id);
                if status.state().terminal() {
                    return status;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn shared_workspace_write_slot_preserves_queued_writes_and_allows_reads() {
    let f = Fixture::new().await;
    let id = f.document().await;
    let writer = f.files.workspace_write.clone().try_acquire_owned().unwrap();
    assert_eq!(*f.save(id, "new contents").state(), State::Queued);
    let scope = f.scope().await;
    let brought = f
        .broker
        .read(f.caller(), Fixture::read_request(*scope.scope_id()))
        .await
        .unwrap();
    assert_eq!(brought.text().as_str(), "first\n日本語\n");
    assert_eq!(*f.receipt(id).state(), State::Queued);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "first\n日本語\n"
    );
    drop(writer);

    let saved = f.terminal(id).await;
    assert_eq!(*saved.state(), State::Saved);
    assert_eq!(*saved.effect(), Effect::Replaced);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "new contents"
    );
    assert_eq!(f.files.workspace_write.available_permits(), 1);
    f.finish().await;
}

#[tokio::test]
async fn one_read_ticket_saves_real_bytes_mode_and_known_status_without_replay() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new().await;
    fs::set_permissions(f.project.join("a.txt"), fs::Permissions::from_mode(0o750)).unwrap();
    let id = f.document().await;
    assert_eq!(*f.save(id, "新しい\r\n").state(), State::Queued);
    let saved = f.terminal(id).await;
    assert_eq!(*saved.state(), State::Saved);
    assert_eq!(*saved.effect(), Effect::Replaced);
    assert_eq!(
        saved.version().as_ref(),
        Some(&core::Version::of("新しい\r\n".as_bytes()))
    );
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "新しい\r\n"
    );
    assert_eq!(
        fs::metadata(f.project.join("a.txt"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o750
    );
    fs::write(f.project.join("a.txt"), "external").unwrap();
    assert_eq!(*f.save(id, "must not replay").state(), State::Saved);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "external"
    );
    f.edit(|s| s.workspaces[0].project_dir = None);
    assert_eq!(*f.receipt(id).state(), State::Saved);
    assert_eq!(*f.save(id, "still no replay").state(), State::Saved);
    f.finish().await;
}
#[tokio::test]
async fn unknown_and_other_owner_document_ids_never_create_writes() {
    let f = Fixture::new().await;
    let id = f.document().await;
    let missing = Id::parse(&sodashitsu_domain::new_id().unwrap().to_string()).unwrap();
    assert!(matches!(
        f.broker.save(
            f.caller(),
            SaveRequest::new(missing, Text::parse("x").unwrap()).unwrap()
        ),
        Err(Failure::NotFound)
    ));
    let other = f.another().await;
    assert!(matches!(
        f.broker.save(
            other,
            SaveRequest::new(id, Text::parse("x").unwrap()).unwrap()
        ),
        Err(Failure::NotFound)
    ));
    assert_eq!(*f.receipt(id).state(), State::Idle);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "first\n日本語\n"
    );
    f.finish().await;
}
#[tokio::test]
async fn queue_reservation_failure_does_not_consume_a_known_idle_document() {
    let f = Fixture::new().await;
    let id = f.document().await;
    let slots = f
        .broker
        .queue
        .clone()
        .try_acquire_many_owned(limits::IO_QUEUE as u32)
        .unwrap();
    assert!(matches!(
        f.broker.save(
            f.caller(),
            SaveRequest::new(id, Text::parse("later").unwrap()).unwrap()
        ),
        Err(Failure::Busy)
    ));
    assert_eq!(*f.receipt(id).state(), State::Idle);
    drop(slots);
    f.save(id, "later");
    assert_eq!(*f.terminal(id).await.state(), State::Saved);
    f.finish().await;
}
#[tokio::test]
async fn changed_file_is_a_known_failure_and_draft_never_overwrites_it() {
    let f = Fixture::new().await;
    let id = f.document().await;
    fs::write(f.project.join("a.txt"), "external edit").unwrap();
    f.save(id, "draft");
    let result = f.terminal(id).await;
    assert_eq!(*result.state(), State::Failed);
    assert_eq!(*result.error(), Some(ErrorCode::FileChanged));
    assert_eq!(*result.effect(), Effect::None);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "external edit"
    );
    f.save(id, "retry");
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "external edit"
    );
    f.finish().await;
}
#[tokio::test]
async fn final_current_predicate_rejects_project_aba_after_file_validation() {
    let f = Fixture::new().await;
    let id = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.before_current.lock().unwrap() = Some(gate.clone());
    f.save(id, "draft");
    gate.wait().await;
    assert_eq!(*f.receipt(id).state(), State::Writing);
    f.edit(|s| s.workspaces[0].project_dir = None);
    f.edit(|s| s.workspaces[0].project_dir = Some(f.project.to_str().unwrap().into()));
    release.send(()).unwrap();
    let result = f.terminal(id).await;
    assert_eq!(*result.state(), State::Failed);
    assert_eq!(*result.error(), Some(ErrorCode::FileStale));
    assert_eq!(*result.effect(), Effect::None);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "first\n日本語\n"
    );
    f.finish().await;
}
#[tokio::test]
async fn committed_write_survives_project_loss_and_cancelled_shutdown_observer() {
    let f = Fixture::new().await;
    let id = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.after_current.lock().unwrap() = Some(gate.clone());
    f.save(id, "committed");
    gate.wait().await;
    assert_eq!(*f.receipt(id).state(), State::Committed);
    f.edit(|s| s.workspaces[0].project_dir = None);
    assert!(
        tokio::time::timeout(Duration::from_millis(10), f.broker.shutdown())
            .await
            .is_err()
    );
    assert_eq!(*f.receipt(id).state(), State::Committed);
    release.send(()).unwrap();
    f.broker.shutdown().await.unwrap();
    assert_eq!(*f.receipt(id).state(), State::Saved);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "committed"
    );
    f.finish().await;
}
#[tokio::test]
async fn an_active_write_does_not_block_readonly_or_start_a_second_write() {
    let f = Fixture::new().await;
    let first = f.document().await;
    let second = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.after_current.lock().unwrap() = Some(gate.clone());
    f.save(first, "first save");
    gate.wait().await;
    f.save(second, "second save");
    let scope = f.scope().await;
    assert_eq!(*f.receipt(second).state(), State::Queued);
    assert_eq!(
        f.broker
            .list(f.caller(), Fixture::list_request(*scope.scope_id()))
            .await
            .unwrap()
            .entries()
            .len(),
        1
    );
    release.send(()).unwrap();
    assert_eq!(*f.terminal(first).await.state(), State::Saved);
    assert_eq!(
        *f.terminal(second).await.error(),
        Some(ErrorCode::FileChanged)
    );
    f.finish().await;
}
#[tokio::test]
async fn scope_and_document_expiry_never_recreate_an_old_write() {
    let f = Fixture::new().await;
    let id = f.document().await;
    f.clock.0.fetch_add(limits::TTL_MS + 1, Ordering::AcqRel);
    assert!(matches!(
        f.broker.save(
            f.caller(),
            SaveRequest::new(id, Text::parse("x").unwrap()).unwrap()
        ),
        Err(Failure::NotFound)
    ));
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "first\n日本語\n"
    );
    f.finish().await;
}
#[tokio::test]
async fn worker_panic_is_unknown_with_no_automatic_replay_and_cleanup_observed() {
    let f = Fixture::new().await;
    let id = f.document().await;
    let (gate, release) = Gate::new();
    gate.panic_after.store(true, Ordering::Release);
    *f.broker.before_current.lock().unwrap() = Some(gate.clone());
    f.save(id, "draft");
    gate.wait().await;
    release.send(()).unwrap();
    let result = f.terminal(id).await;
    assert_eq!(*result.state(), State::Unknown);
    assert_eq!(*result.effect(), Effect::None);
    assert_eq!(*result.error(), Some(ErrorCode::FileResultUnknown));
    assert!(!result.cleanup_incomplete());
    f.save(id, "retry");
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "first\n日本語\n"
    );
    assert_eq!(fs::read_dir(&f.project).unwrap().count(), 1);
    f.finish().await;
}

#[tokio::test]
async fn actual_cleanup_error_retains_replaced_effect_and_failed_receipt() {
    let f = Fixture::new().await;
    let id = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.after_current.lock().unwrap() = Some(gate.clone());
    f.save(id, "replaced");
    gate.wait().await;
    let temporary = fs::read_dir(&f.project)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(".soda-tmp-")
        })
        .unwrap();
    fs::write(temporary.join("foreign"), "preserve").unwrap();
    release.send(()).unwrap();
    let result = f.terminal(id).await;
    assert_eq!(*result.state(), State::Failed);
    assert_eq!(*result.effect(), Effect::Replaced);
    assert!(*result.cleanup_incomplete());
    assert_eq!(*result.error(), Some(ErrorCode::FileIo));
    assert!(result.version().is_none());
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "replaced"
    );
    assert_eq!(
        fs::read_to_string(temporary.join("foreign")).unwrap(),
        "preserve"
    );
    f.finish().await;
}
#[tokio::test]
async fn rename_error_with_uncertain_effect_is_unknown_and_cannot_retry() {
    let f = Fixture::new().await;
    let id = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.after_current.lock().unwrap() = Some(gate.clone());
    f.save(id, "draft");
    gate.wait().await;
    fs::remove_file(f.project.join("a.txt")).unwrap();
    fs::create_dir(f.project.join("a.txt")).unwrap();
    release.send(()).unwrap();
    let result = f.terminal(id).await;
    assert_eq!(*result.state(), State::Unknown);
    assert_eq!(*result.effect(), Effect::Unknown);
    assert_eq!(*result.error(), Some(ErrorCode::FileResultUnknown));
    assert_eq!(*f.save(id, "retry").state(), State::Unknown);
    assert!(f.project.join("a.txt").is_dir());
    f.finish().await;
}
#[tokio::test]
async fn precommit_deadline_is_checked_after_final_file_validation() {
    let f = Fixture::new().await;
    let id = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.before_current.lock().unwrap() = Some(gate.clone());
    let deadline = Instant::now() + Duration::from_millis(30);
    f.broker
        .save_before(
            f.caller(),
            SaveRequest::new(id, Text::parse("too late").unwrap()).unwrap(),
            deadline,
        )
        .unwrap();
    gate.wait().await;
    tokio::time::sleep_until(tokio::time::Instant::from_std(
        deadline + Duration::from_millis(1),
    ))
    .await;
    release.send(()).unwrap();
    let result = f.terminal(id).await;
    assert_eq!(*result.state(), State::Failed);
    assert_eq!(*result.error(), Some(ErrorCode::FileTimeout));
    assert_eq!(*result.effect(), Effect::None);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "first\n日本語\n"
    );
    f.finish().await;
}
#[tokio::test]
async fn stop_cancels_queued_and_preparing_writes_but_joins_actual_work() {
    let f = Fixture::new().await;
    let first = f.document().await;
    let second = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.gate.lock().unwrap() = Some(gate.clone());
    f.save(first, "first");
    gate.wait().await;
    f.save(second, "second");
    assert!(
        tokio::time::timeout(Duration::from_millis(10), f.broker.shutdown())
            .await
            .is_err()
    );
    tokio::time::timeout(Duration::from_secs(1), gate.wait_cancelled())
        .await
        .unwrap();
    assert_eq!(*f.receipt(second).state(), State::Cancelled);
    release.send(()).unwrap();
    f.broker.shutdown().await.unwrap();
    assert_eq!(*f.receipt(first).state(), State::Cancelled);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "first\n日本語\n"
    );
    f.finish().await;
}
#[tokio::test]
async fn accepted_nonterminal_receipt_survives_ttl_without_extending_or_replaying() {
    let f = Fixture::new().await;
    let id = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.after_current.lock().unwrap() = Some(gate.clone());
    f.save(id, "committed");
    gate.wait().await;
    f.clock.0.fetch_add(limits::TTL_MS + 1, Ordering::AcqRel);
    assert_eq!(*f.receipt(id).state(), State::Committed);
    assert_eq!(*f.save(id, "replay").state(), State::Committed);
    release.send(()).unwrap();
    f.broker.shutdown().await.unwrap();
    assert!(matches!(
        f.broker
            .status(&f.caller(), StatusRequest::new(id).unwrap()),
        Err(Failure::NotFound)
    ));
    assert!(matches!(
        f.broker.save(
            f.caller(),
            SaveRequest::new(id, Text::parse("new").unwrap()).unwrap()
        ),
        Err(Failure::NotFound)
    ));
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "committed"
    );
    f.finish().await;
}
#[tokio::test]
async fn actual_logout_before_final_authority_check_prevents_replacement() {
    let f = Fixture::new().await;
    let id = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.before_current.lock().unwrap() = Some(gate.clone());
    f.save(id, "draft");
    gate.wait().await;
    auth_command(
        &f.auth,
        Command::Logout {
            session_id: f.secret.clone(),
        },
    )
    .await
    .unwrap();
    release.send(()).unwrap();
    f.broker.shutdown().await.unwrap();
    let status = f
        .broker
        .records
        .lock()
        .unwrap()
        .documents
        .get(&id.as_uuid())
        .unwrap()
        .status()
        .unwrap();
    assert_eq!(*status.state(), State::Cancelled);
    assert_eq!(*status.effect(), Effect::None);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "first\n日本語\n"
    );
    f.finish().await;
}

#[tokio::test]
async fn queued_write_deadline_expires_without_claiming_the_active_write_lane() {
    let f = Fixture::new().await;
    let first = f.document().await;
    let second = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.after_current.lock().unwrap() = Some(gate.clone());
    f.save(first, "first");
    gate.wait().await;
    f.broker
        .save_before(
            f.caller(),
            SaveRequest::new(second, Text::parse("too late").unwrap()).unwrap(),
            Instant::now() + Duration::from_millis(10),
        )
        .unwrap();
    let result = f.terminal(second).await;
    assert_eq!(*result.state(), State::Failed);
    assert_eq!(*result.error(), Some(ErrorCode::FileTimeout));
    assert_eq!(*result.effect(), Effect::None);
    assert_eq!(*f.receipt(first).state(), State::Committed);
    assert_eq!(f.broker.queue.available_permits(), limits::IO_QUEUE);
    release.send(()).unwrap();
    assert_eq!(*f.terminal(first).await.state(), State::Saved);
    f.finish().await;
}
#[tokio::test]
async fn owner_abort_retains_actual_commit_and_records_unknown_effect_after_settlement() {
    let f = Fixture::new().await;
    let id = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.after_current.lock().unwrap() = Some(gate.clone());
    f.save(id, "actual replacement");
    gate.wait().await;
    f.broker.owner.get().unwrap().abort_for_test().await;
    assert_eq!(f.broker.shutdown().await, Err(Failure::Internal));
    assert_eq!(f.clients.status(), Status::Fault);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "first\n日本語\n"
    );
    release.send(()).unwrap();
    let result = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let status = f
                .broker
                .records
                .lock()
                .unwrap()
                .documents
                .get(&id.as_uuid())
                .unwrap()
                .status()
                .unwrap();
            if status.state().terminal() {
                break status;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(*result.state(), State::Unknown);
    assert_eq!(*result.effect(), Effect::Replaced);
    assert_eq!(*result.error(), Some(ErrorCode::FileResultUnknown));
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "actual replacement"
    );
    f.controller.stop_now();
    finish_auth(&f.auth, &f.files).await.unwrap();
    let path = f.path.clone();
    drop(f);
    fs::remove_dir_all(path).unwrap();
}

#[tokio::test]
async fn commit_in_progress_outlives_precommit_deadline_and_settles_actual_success() {
    let f = Fixture::new().await;
    let id = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.after_current.lock().unwrap() = Some(gate.clone());
    let deadline = Instant::now() + Duration::from_millis(30);
    f.broker
        .save_before(
            f.caller(),
            SaveRequest::new(id, Text::parse("after deadline").unwrap()).unwrap(),
            deadline,
        )
        .unwrap();
    gate.wait().await;
    tokio::time::sleep_until(tokio::time::Instant::from_std(
        deadline + Duration::from_millis(5),
    ))
    .await;
    assert_eq!(*f.receipt(id).state(), State::Committed);
    release.send(()).unwrap();
    let result = f.terminal(id).await;
    assert_eq!(*result.state(), State::Saved);
    assert_eq!(*result.effect(), Effect::Replaced);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "after deadline"
    );
    f.finish().await;
}

#[tokio::test]
async fn nonwritable_ticket_is_rejected_before_queue_admission_and_stays_idle() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new().await;
    fs::set_permissions(f.project.join("a.txt"), fs::Permissions::from_mode(0o1755)).unwrap();
    let id = f.document().await;
    let available = f.broker.queue.available_permits();
    assert!(matches!(
        f.broker.save(
            f.caller(),
            SaveRequest::new(id, Text::parse("x").unwrap()).unwrap()
        ),
        Err(Failure::Unsupported)
    ));
    assert_eq!(*f.receipt(id).state(), State::Idle);
    assert_eq!(f.broker.queue.available_permits(), available);
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "first\n日本語\n"
    );
    f.finish().await;
}
#[tokio::test]
async fn project_loss_cancels_pending_write_and_frees_queue_while_commit_is_blocked() {
    let f = Fixture::new().await;
    let first = f.document().await;
    let second = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.after_current.lock().unwrap() = Some(gate.clone());
    f.save(first, "committed");
    gate.wait().await;
    f.save(second, "pending");
    f.edit(|s| s.workspaces[0].project_dir = None);
    f.broker
        .scope(f.caller(), ScopeRequest::new(f.workspaces[1]).unwrap())
        .await
        .unwrap();
    let pending = f.receipt(second);
    assert_eq!(*pending.state(), State::Cancelled);
    assert_eq!(*f.receipt(first).state(), State::Committed);
    assert_eq!(f.broker.queue.available_permits(), limits::IO_QUEUE);
    release.send(()).unwrap();
    assert_eq!(*f.terminal(first).await.state(), State::Saved);
    f.finish().await;
}
#[tokio::test]
async fn logout_cancels_pending_write_and_frees_queue_before_active_commit_settles() {
    let f = Fixture::new().await;
    let first = f.document().await;
    let second = f.document().await;
    let (gate, release) = Gate::new();
    *f.broker.after_current.lock().unwrap() = Some(gate.clone());
    f.save(first, "committed");
    gate.wait().await;
    f.save(second, "pending");
    auth_command(
        &f.auth,
        Command::Logout {
            session_id: f.secret.clone(),
        },
    )
    .await
    .unwrap();
    let fresh = f.another().await;
    f.broker
        .scope(fresh, ScopeRequest::new(f.workspaces[1]).unwrap())
        .await
        .unwrap();
    let pending = f
        .broker
        .records
        .lock()
        .unwrap()
        .documents
        .get(&second.as_uuid())
        .unwrap()
        .status()
        .unwrap();
    assert_eq!(*pending.state(), State::Cancelled);
    assert_eq!(f.broker.queue.available_permits(), limits::IO_QUEUE);
    release.send(()).unwrap();
    f.broker.shutdown().await.unwrap();
    assert_eq!(
        fs::read_to_string(f.project.join("a.txt")).unwrap(),
        "committed"
    );
    f.finish().await;
}
