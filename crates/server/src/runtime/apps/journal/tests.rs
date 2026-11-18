use super::*;
use crate::{
    auth::{Command, Reply},
    runtime::{apps::tests::Fixture, auth_command},
};
fn config(id: Id) -> Intent {
    Intent::Config(ConfigRequest::from_value(json!({"operation_id":id,"expected_revision":1,"change":{"kind":"set_project","workspace_id":Id::new().unwrap(),"project_dir":null}})).unwrap())
}
fn call(id: Id) -> Intent {
    Intent::Call(Arc::new(CallRequest::from_value(json!({"call_id":id,"extension_key":"user:journal-test","target":{"kind":"pane","id":"aaaa","instance_id":null},"operation":"run","params":{}})).unwrap()))
}
fn target(run: Id) -> CallTarget {
    CallTarget::from_value(json!({"workspace_id":Id::new().unwrap(),"tab_id":Id::new().unwrap(),"pane_id":Id::new().unwrap(),"instance_id":Id::new().unwrap(),"run_id":run,"registration_version":Id::new().unwrap(),"extension_key":"user:journal-test"})).unwrap()
}
fn completed(effect: Effect) -> Completion {
    Completion {
        status: Status::Succeeded,
        effect,
        error: None,
        result_json: Some(JsonText::result(&json!({"u64":u64::MAX})).unwrap()),
        author_error: None,
        cleanup_incomplete: false,
    }
}
fn accepted(result: Result<Reservation>, id: Id) {
    match result.unwrap() {
        Reservation::New(actual) => assert_eq!(actual, id),
        Reservation::Known(_) => panic!("new acceptance required"),
    }
}
#[tokio::test]
async fn known_intent_is_read_only_conflicting_intent_and_foreign_domain_or_session_are_rejected() {
    let f = Fixture::new(false).await;
    let journal = Journal::start();
    let j = &journal;
    let caller = f.apps.caller(f.secret.clone()).unwrap();
    let id = Id::new().unwrap();
    let intent = config(id);
    accepted(j.reserve(caller.clone(), intent.clone(), None), id);
    let known = match j.reserve(caller.clone(), intent, None).unwrap() {
        Reservation::Known(v) => v,
        _ => panic!("must not accept twice"),
    };
    let different = j.reserve(caller.clone(), config(id), None);
    let domain = j.get(&caller, id, Domain::Call);
    let Reply::Login {
        session_id: Some(other),
    } = auth_command(
        &f.auth,
        Command::Login {
            token: f.token.clone(),
        },
    )
    .await
    .unwrap()
    else {
        panic!("login")
    };
    let other = f.apps.caller(other).unwrap();
    let foreign = j.get(&other, id, Domain::Config);
    let foreign_reserve = j.reserve(other, config(id), None);
    j.finish(id, completed(Effect::Applied)).unwrap();
    let result = j.get(&caller, id, Domain::Config).unwrap();
    journal.shutdown().await.unwrap();
    f.finish().await;
    assert_eq!(known["status"], "queued");
    assert!(matches!(different, Err(Error::Conflict)));
    assert!(matches!(domain, Err(Error::NotFound)));
    assert!(matches!(foreign, Err(Error::NotFound)));
    assert!(matches!(foreign_reserve, Err(Error::Conflict)));
    assert_eq!(result["result_json"], "{\"u64\":18446744073709551615}");
    assert!(result.get("intent").is_none());
    assert!(result.get("caller").is_none());
}
#[tokio::test]
async fn all_record_capacity_includes_config_calls_and_unsettled_config_without_early_eviction() {
    let f = Fixture::new(false).await;
    let journal = Journal::start();
    let j = &journal;
    let caller = f.apps.caller(f.secret.clone()).unwrap();
    let first = Id::new().unwrap();
    accepted(j.reserve(caller.clone(), config(first), None), first);
    j.begin_config(first).unwrap();
    for _ in 1..limits::JOURNAL_RECORDS {
        let id = Id::new().unwrap();
        accepted(j.reserve(caller.clone(), config(id), None), id);
    }
    let overflow = Id::new().unwrap();
    let full = j.reserve(caller.clone(), config(overflow), None);
    j.finish(first, completed(Effect::Applied)).unwrap();
    let full_terminal = j.reserve(caller.clone(), config(overflow), None);
    let before = j.get(&caller, first, Domain::Config).unwrap();
    journal.shutdown().await.unwrap();
    f.finish().await;
    assert!(matches!(full, Err(Error::Busy)));
    assert!(matches!(full_terminal, Err(Error::Busy)));
    assert_eq!(before["status"], "succeeded");
}
#[tokio::test]
async fn run_pending_limit_is_checked_before_acceptance_and_terminal_releases_only_its_run_slot() {
    let f = Fixture::new(false).await;
    let journal = Journal::start();
    let j = &journal;
    let caller = f.apps.caller(f.secret.clone()).unwrap();
    let run = Id::new().unwrap();
    let mut ids = Vec::new();
    for _ in 0..limits::RUN_PENDING {
        let id = Id::new().unwrap();
        accepted(j.reserve(caller.clone(), call(id), Some(target(run))), id);
        ids.push(id);
    }
    let next = Id::new().unwrap();
    let rejected = j.reserve(caller.clone(), call(next), Some(target(run)));
    let absent = j.get(&caller, next, Domain::Call);
    j.finish(ids[0], Completion::rejected("not_sent")).unwrap();
    accepted(
        j.reserve(caller.clone(), call(next), Some(target(run))),
        next,
    );
    journal.shutdown().await.unwrap();
    f.finish().await;
    assert!(matches!(rejected, Err(Error::Busy)));
    assert!(matches!(absent, Err(Error::NotFound)));
}
#[tokio::test]
async fn session_rate_is_shared_across_runs_and_recovers_without_replaying_known_calls() {
    let f = Fixture::new(false).await;
    f.finish_extensions_before_virtual_time().await;
    let journal = Journal::start();
    let j = &journal;
    let caller = f.apps.caller(f.secret.clone()).unwrap();
    let run = Id::new().unwrap();
    let mut first = None;
    for _ in 0..limits::CALL_RATE {
        let id = Id::new().unwrap();
        let intent = call(id);
        let t = target(run);
        accepted(
            j.reserve(caller.clone(), intent.clone(), Some(t.clone())),
            id,
        );
        j.finish(id, Completion::rejected("not_sent")).unwrap();
        first.get_or_insert((intent, t));
    }
    let denied = Id::new().unwrap();
    let limited = j.reserve(
        caller.clone(),
        call(denied),
        Some(target(Id::new().unwrap())),
    );
    let (intent, t) = first.unwrap();
    let known = j.reserve(caller.clone(), intent, Some(t)).unwrap();
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(1)).await;
    accepted(
        j.reserve(caller.clone(), call(denied), Some(target(run))),
        denied,
    );
    tokio::time::resume();
    journal.shutdown().await.unwrap();
    f.finish().await;
    assert!(matches!(limited, Err(Error::Busy)));
    assert!(matches!(known, Reservation::Known(_)));
}
#[tokio::test]
async fn owned_deadline_worker_settles_unobserved_queued_and_sent_calls_with_actual_delivery() {
    let f = Fixture::new(false).await;
    f.finish_extensions_before_virtual_time().await;
    let journal = Journal::start();
    let j = &journal;
    let caller = f.apps.caller(f.secret.clone()).unwrap();
    let queued = Id::new().unwrap();
    let sent = Id::new().unwrap();
    let run = Id::new().unwrap();
    accepted(
        j.reserve(caller.clone(), call(queued), Some(target(run))),
        queued,
    );
    accepted(
        j.reserve(caller.clone(), call(sent), Some(target(run))),
        sent,
    );
    j.with_record(sent, |r| {
        r.status = Status::Running;
        r.effect = Effect::Enqueued;
        Ok(())
    })
    .unwrap();
    drop(caller);
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(limits::CALL_TIMEOUT_SECS)).await;
    for _ in 0..20 {
        if j.state.lock().unwrap().records[&queued]
            .terminal_at
            .is_some()
        {
            break;
        }
        tokio::task::yield_now().await;
    }
    let (q, s) = {
        let state = j.state.lock().unwrap();
        (
            state.records[&queued].value(queued),
            state.records[&sent].value(sent),
        )
    };
    let at = j.state.lock().unwrap().records[&sent].terminal_at;
    tokio::time::resume();
    let caller = f.apps.caller(f.secret.clone()).unwrap();
    let observed = j.get(&caller, sent, Domain::Call).unwrap();
    let stable = j.state.lock().unwrap().records[&sent].terminal_at == at;
    journal.shutdown().await.unwrap();
    f.finish().await;
    assert_eq!(q["status"], "rejected");
    assert_eq!(q["effect"], "none");
    assert_eq!(s["status"], "uncertain");
    assert_eq!(s["effect"], "enqueued");
    assert_eq!(s["delivery"], "enqueued");
    assert_eq!(s, observed);
    assert!(stable);
}
#[tokio::test]
async fn config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention() {
    let f = Fixture::new(false).await;
    f.finish_extensions_before_virtual_time().await;
    let journal = Journal::start();
    let j = &journal;
    let caller = f.apps.caller(f.secret.clone()).unwrap();
    let id = Id::new().unwrap();
    accepted(j.reserve(caller.clone(), config(id), None), id);
    j.begin_config(id).unwrap();
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(31)).await;
    let uncertain = j.get(&caller, id, Domain::Config).unwrap();
    tokio::time::advance(Duration::from_secs(301)).await;
    let retained = j.get(&caller, id, Domain::Config).is_ok();
    j.finish(id, completed(Effect::Applied)).unwrap();
    let settled = j.get(&caller, id, Domain::Config).unwrap();
    tokio::time::advance(Duration::from_secs(299)).await;
    let almost = j.get(&caller, id, Domain::Config).is_ok();
    tokio::time::advance(Duration::from_secs(1)).await;
    let expired = j.get(&caller, id, Domain::Config);
    tokio::time::resume();
    journal.shutdown().await.unwrap();
    f.finish().await;
    assert_eq!(uncertain["status"], "uncertain");
    assert_eq!(uncertain["effect"], "unknown");
    assert!(retained);
    assert_eq!(settled["status"], "succeeded");
    assert_eq!(settled["effect"], "applied");
    assert!(almost);
    assert!(matches!(expired, Err(Error::NotFound)));
}
#[tokio::test]
async fn shutdown_joins_deadline_owner_rejects_queued_and_preserves_unsettled_io_as_incomplete() {
    let f = Fixture::new(false).await;
    let journal = Journal::start();
    let j = &journal;
    let caller = f.apps.caller(f.secret.clone()).unwrap();
    let queued = Id::new().unwrap();
    let running = Id::new().unwrap();
    accepted(j.reserve(caller.clone(), config(queued), None), queued);
    accepted(j.reserve(caller.clone(), config(running), None), running);
    j.begin_config(running).unwrap();
    let stopped = j.shutdown().await;
    let q = j.get(&caller, queued, Domain::Config).unwrap();
    let r = j.get(&caller, running, Domain::Config).unwrap();
    let closed = j.reserve(caller, config(Id::new().unwrap()), None);
    let joined = j.join.lock().await.is_none();
    j.finish(running, completed(Effect::Applied)).unwrap();
    let settled = j.shutdown().await;
    journal.shutdown().await.unwrap();
    f.finish().await;
    assert_eq!(stopped, Err(Error::ShutdownIncomplete));
    assert_eq!(q["effect"], "none");
    assert_eq!(q["error"], "closed");
    assert_eq!(r["status"], "uncertain");
    assert!(matches!(closed, Err(Error::Closed)));
    assert!(joined);
    assert_eq!(settled, Ok(()));
}
#[tokio::test]
async fn idle_worker_has_no_timer_and_does_not_keep_its_owner_alive() {
    let j = Journal::start();
    assert!(j.state.lock().unwrap().next().is_none());
    let weak = Arc::downgrade(&j);
    let join = j.join.lock().await.take().unwrap();
    drop(j);
    tokio::time::timeout(Duration::from_secs(1), join)
        .await
        .unwrap()
        .unwrap();
    assert!(weak.upgrade().is_none());
}
