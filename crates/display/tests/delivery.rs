use serde_json::json;
use sodashitsu_display::{
    Action, Close, ClosedReason, Command, Error, Id, Model, Now, Owner, Scope, Send, Set,
};
use std::cell::Cell;

fn id() -> Id {
    Id::new().unwrap()
}
fn now(ms: u64) -> Now {
    Now::new(ms, ms).unwrap()
}
fn owner(m: &mut Model, allow: bool) -> Id {
    let id = id();
    m.register_owner(Owner::new(id, "extension", Scope::Project, allow).unwrap())
        .unwrap();
    id
}
fn set(pane: Id, format: &str, content: &str) -> Set {
    let Command::Set(input) = Command::from_value(
        "display.set",
        Some(&json!({"paneId":pane,"name":"x","kind":"panel","format":format,"content":content})),
    )
    .unwrap() else {
        unreachable!()
    };
    input
}
fn send(pane: Id, name: &str) -> Send {
    let Command::Send(input) = Command::from_value(
        "display.send",
        Some(&json!({"paneId":pane,"name":name,"data":{"secret":u64::MAX}})),
    )
    .unwrap() else {
        unreachable!()
    };
    input
}

#[test]
fn set_rate_survives_close_and_registration_refresh_until_run_stops() {
    let mut m = Model::new(id());
    let run = owner(&mut m, false);
    let pane = id();
    for _ in 0..10 {
        m.set(run, set(pane, "text", "one"), now(0)).unwrap();
        m.close(run, Close::All { pane }, now(0)).unwrap();
    }
    let identity = m.owner(run).unwrap().clone();
    assert!(!m.register_owner(identity).unwrap());
    assert_eq!(
        m.set(run, set(pane, "text", "rejected"), now(99))
            .unwrap_err(),
        Error::RateLimited
    );
    assert_eq!(m.usage().displays, 0);
    m.set(run, set(pane, "text", "yes"), now(100)).unwrap();
    m.close_owner(run, now(100)).unwrap();
    let fresh = owner(&mut m, false);
    m.set(fresh, set(pane, "text", "fresh-run"), now(100))
        .unwrap();
}

#[test]
fn byte_rate_is_charged_for_updates_and_cannot_be_reset_by_close() {
    let mut m = Model::new(id());
    let run = owner(&mut m, false);
    let pane = id();
    let body = "x".repeat(2 * 1024 * 1024);
    for _ in 0..4 {
        m.set(run, set(pane, "text", &body), now(0)).unwrap();
    }
    let kept = m.list(run, pane, now(0)).unwrap().remove(0);
    assert_eq!(
        m.set(run, set(pane, "text", "no"), now(0)).unwrap_err(),
        Error::RateLimited
    );
    assert_eq!(
        m.observe(kept.target(), now(0)).unwrap().content().bytes(),
        body.len()
    );
    m.close(run, Close::All { pane }, now(0)).unwrap();
    assert_eq!(
        m.set(run, set(pane, "text", &body), now(999)).unwrap_err(),
        Error::RateLimited
    );
    m.set(run, set(pane, "text", &body), now(1000)).unwrap();
}

#[test]
fn send_is_current_script_only_and_unknown_names_do_not_consume_or_grow_buckets() {
    let mut m = Model::new(id());
    let run = owner(&mut m, true);
    let other = owner(&mut m, true);
    let denied = owner(&mut m, false);
    let pane = id();
    assert_eq!(
        m.prepare_send(run, send(pane, "x"), now(0)).unwrap_err(),
        Error::ScriptDisabled
    );
    m.set_script_policy(true, now(0)).unwrap();
    m.set(run, set(pane, "text", "static"), now(0)).unwrap();
    assert_eq!(
        m.prepare_send(run, send(pane, "x"), now(0)).unwrap_err(),
        Error::Unsupported
    );
    m.set(run, set(pane, "script-html", "script"), now(0))
        .unwrap();
    for _ in 0..100 {
        assert_eq!(
            m.prepare_send(run, send(pane, "missing"), now(0))
                .unwrap_err(),
            Error::NotFound
        );
        assert_eq!(
            m.prepare_send(id(), send(pane, "x"), now(0)).unwrap_err(),
            Error::NotFound
        );
    }
    assert_eq!(
        m.prepare_send(other, send(pane, "x"), now(0)).unwrap_err(),
        Error::NotFound
    );
    assert_eq!(
        m.prepare_send(denied, send(pane, "x"), now(0)).unwrap_err(),
        Error::Unsupported
    );
    let usage = m.usage();
    for _ in 0..20 {
        let p = m.prepare_send(run, send(pane, "x"), now(0)).unwrap();
        assert_eq!(p.data().value(), &json!({"secret":u64::MAX}));
        assert!(!format!("{p:?}").contains(&u64::MAX.to_string()));
    }
    assert_eq!(
        m.prepare_send(run, send(pane, "x"), now(49)).unwrap_err(),
        Error::RateLimited
    );
    m.prepare_send(run, send(pane, "x"), now(50)).unwrap();
    assert_eq!(m.usage(), usage);
}

#[test]
fn send_rate_survives_new_versions_and_prepared_data_expires_with_target_or_policy() {
    let mut m = Model::new(id());
    let run = owner(&mut m, true);
    let pane = id();
    m.set_script_policy(true, now(0)).unwrap();
    m.set(run, set(pane, "script-html", "old"), now(0)).unwrap();
    let old = m.prepare_send(run, send(pane, "x"), now(0)).unwrap();
    m.current_send(&old, now(0)).unwrap();
    m.set(run, set(pane, "script-html", "new"), now(0)).unwrap();
    assert_eq!(m.current_send(&old, now(0)), Err(Error::NotFound));
    for _ in 1..20 {
        m.prepare_send(run, send(pane, "x"), now(0)).unwrap();
    }
    m.close(run, Close::All { pane }, now(0)).unwrap();
    m.set(run, set(pane, "script-html", "again"), now(0))
        .unwrap();
    assert_eq!(
        m.prepare_send(run, send(pane, "x"), now(0)).unwrap_err(),
        Error::RateLimited
    );
    let pending = m.prepare_send(run, send(pane, "x"), now(50)).unwrap();
    m.set_script_policy(false, now(50)).unwrap();
    assert_eq!(m.current_send(&pending, now(50)), Err(Error::NotFound));
    assert_eq!(
        m.prepare_send(run, send(pane, "x"), now(50)).unwrap_err(),
        Error::ScriptDisabled
    );
}

#[test]
fn action_delivery_callback_runs_once_only_for_current_owner_and_target() {
    let mut m = Model::new(id());
    let run = owner(&mut m, false);
    let other = owner(&mut m, false);
    let pane = id();
    let first = m.set(run, set(pane, "text", "old"), now(0)).unwrap();
    let operation = id();
    let action =
        Action::from_value(&json!({"action":"go","data":{"secret":"private-value"}})).unwrap();
    let prepared = m
        .prepare_action(first.target(), operation, action.clone(), now(0))
        .unwrap();
    assert_eq!(prepared.operation_id(), operation);
    assert_eq!(prepared.action().name().as_str(), "go");
    assert!(!format!("{prepared:?}").contains("private-value"));
    let calls = Cell::new(0);
    let send = || {
        calls.set(calls.get() + 1);
        "accepted"
    };
    assert_eq!(
        m.with_current_action(run, prepared.metadata().target(), now(0), send),
        Ok("accepted")
    );
    assert_eq!(calls.get(), 1);
    assert_eq!(
        m.with_current_action(other, first.target(), now(0), send),
        Err(Error::NotFound)
    );
    m.set(run, set(pane, "text", "new"), now(0)).unwrap();
    assert_eq!(
        m.with_current_action(run, first.target(), now(0), send),
        Err(Error::NotFound)
    );
    assert_eq!(
        m.prepare_action(first.target(), id(), action, now(0))
            .unwrap_err(),
        Error::NotFound
    );
    assert_eq!(calls.get(), 1);
}

#[test]
fn action_delivery_is_blocked_by_policy_scope_and_ttl_before_transport() {
    let mut m = Model::new(id());
    let run = owner(&mut m, true);
    let pane = id();
    m.set_script_policy(true, now(0)).unwrap();
    let meta = m
        .set(run, set(pane, "script-html", "script"), now(0))
        .unwrap();
    let calls = Cell::new(0);
    let send = || {
        calls.set(calls.get() + 1);
    };
    m.with_current_action(run, meta.target(), now(0), send)
        .unwrap();
    m.set_script_policy(false, now(0)).unwrap();
    assert_eq!(
        m.with_current_action(run, meta.target(), now(0), send),
        Err(Error::NotFound)
    );
    let meta = m.set(run, set(pane, "text", "text"), now(0)).unwrap();
    m.close_owner_pane(run, pane, now(0)).unwrap();
    assert_eq!(
        m.with_current_action(run, meta.target(), now(0), send),
        Err(Error::NotFound)
    );
    let Command::Set(ttl)=Command::from_value("display.set",Some(&json!({"paneId":pane,"name":"x","kind":"band","format":"text","content":"ttl","ttlMs":1000}))).unwrap() else {unreachable!()};
    let meta = m.set(run, ttl, now(0)).unwrap();
    assert_eq!(
        m.with_current_action(run, meta.target(), now(1000), send),
        Err(Error::NotFound)
    );
    m.dismiss(meta.target(), ClosedReason::Dismissed, now(999))
        .unwrap();
    assert_eq!(calls.get(), 1);
}
