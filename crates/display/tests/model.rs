use serde_json::{Value, json};
use sodashitsu_display::{
    Close, ClosedReason, Command, Error, Id, Model, Now, Owner, Scope, Set, limits,
};
use std::collections::BTreeSet;

fn id() -> Id {
    Id::new().unwrap()
}
fn now(ms: u64) -> Now {
    Now::new(ms, 1_000_000 + ms).unwrap()
}
fn owner(model: &mut Model, script: bool) -> Id {
    let run = id();
    model
        .register_owner(Owner::new(run, "extension", Scope::User, script).unwrap())
        .unwrap();
    run
}
fn input(pane: Id, name: &str, content: &str, extra: Value) -> Set {
    let mut value =
        json!({"paneId":pane,"name":name,"kind":"panel","format":"text","content":content});
    value
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    match Command::from_value("display.set", Some(&value)).unwrap() {
        Command::Set(set) => set,
        _ => unreachable!(),
    }
}

#[test]
fn update_keeps_id_rotates_version_and_stale_targets_cannot_read_or_close() {
    let mut m = Model::new(id());
    let run = owner(&mut m, false);
    let pane = id();
    let first = m
        .set(run, input(pane, "status", "old-secret", json!({})), now(0))
        .unwrap();
    let held = m.observe(first.target(), now(0)).unwrap();
    let second = m
        .set(
            run,
            input(pane, "status", "new", json!({"title":"private-title"})),
            now(1),
        )
        .unwrap();
    assert_eq!(first.target().id(), second.target().id());
    assert_ne!(first.target().version(), second.target().version());
    assert_eq!(
        m.observe(first.target(), now(1)).unwrap_err(),
        Error::NotFound
    );
    assert_eq!(
        m.dismiss(first.target(), ClosedReason::Dismissed, now(1))
            .unwrap_err(),
        Error::NotFound
    );
    assert_eq!(
        m.observe(second.target(), now(1))
            .unwrap()
            .content()
            .as_str(),
        "new"
    );
    assert_eq!(held.content().as_str(), "old-secret");
    assert_eq!(m.usage().bytes, 3);
    let debug = format!("{m:?} {held:?} {second:?}");
    assert!(!debug.contains("old-secret"));
    assert!(!debug.contains("private-title"));
    m.close(run, Close::All { pane }, now(2)).unwrap();
    let third = m
        .set(run, input(pane, "status", "", json!({})), now(3))
        .unwrap();
    assert_ne!(second.target().id(), third.target().id());
    assert_eq!(held.content().as_str(), "old-secret");
}

#[test]
fn ownership_conflicts_and_close_are_scoped_without_mutation_on_failure() {
    let mut m = Model::new(id());
    let a = owner(&mut m, false);
    let b = owner(&mut m, false);
    let pane = id();
    let first = m
        .set(a, input(pane, "x", "kept", json!({})), now(0))
        .unwrap();
    assert_eq!(
        m.set(b, input(pane, "x", "forged", json!({})), now(1))
            .unwrap_err(),
        Error::Conflict
    );
    assert_eq!(
        m.set(id(), input(pane, "y", "unknown", json!({})), now(1))
            .unwrap_err(),
        Error::NotFound
    );
    assert!(m.list(b, pane, now(1)).unwrap().is_empty());
    assert!(m.close(b, Close::All { pane }, now(1)).unwrap().is_empty());
    assert_eq!(
        m.observe(first.target(), now(1))
            .unwrap()
            .content()
            .as_str(),
        "kept"
    );
    let closed = m.close(a, Close::All { pane }, now(2)).unwrap();
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].reason(), ClosedReason::Closed);
    assert!(m.close(a, Close::All { pane }, now(3)).unwrap().is_empty());
    assert_eq!(m.usage().owners, 2);
}

#[test]
fn owner_slots_are_immutable_until_run_stops() {
    let mut m = Model::new(id());
    let first = owner(&mut m, false);
    assert!(
        !m.register_owner(Owner::new(first, "extension", Scope::User, false).unwrap())
            .unwrap()
    );
    for changed in [
        Owner::new(first, "changed", Scope::User, false).unwrap(),
        Owner::new(first, "extension", Scope::Project, false).unwrap(),
        Owner::new(first, "extension", Scope::User, true).unwrap(),
    ] {
        assert_eq!(m.register_owner(changed), Err(Error::Conflict));
    }
    for _ in 1..limits::OWNER_SLOTS {
        owner(&mut m, false);
    }
    assert_eq!(
        m.register_owner(Owner::new(id(), "extra", Scope::User, false).unwrap()),
        Err(Error::Limit)
    );
    m.close_owner(first, now(1)).unwrap();
    assert!(m.owner(first).is_none());
    owner(&mut m, false);
    assert_eq!(m.usage().owners, limits::OWNER_SLOTS);
    for name in ["", "bad\nname"] {
        assert_eq!(
            Owner::new(id(), name, Scope::User, false).unwrap_err(),
            Error::Invalid
        );
    }
}

#[test]
fn pane_kind_limits_allow_updates_and_keep_other_kinds_independent() {
    let mut m = Model::new(id());
    let run = owner(&mut m, false);
    let pane = id();
    for n in 0..4 {
        m.set(run, input(pane, &format!("p{n}"), "p", json!({})), now(0))
            .unwrap();
    }
    for n in 0..2 {
        m.set(
            run,
            input(pane, &format!("b{n}"), "b", json!({"kind":"band"})),
            now(0),
        )
        .unwrap();
    }
    assert_eq!(
        m.set(run, input(pane, "p4", "x", json!({})), now(0))
            .unwrap_err(),
        Error::Limit
    );
    assert_eq!(
        m.set(run, input(pane, "b2", "x", json!({"kind":"band"})), now(0))
            .unwrap_err(),
        Error::Limit
    );
    m.set(run, input(pane, "p0", "replacement", json!({})), now(0))
        .unwrap();
    assert_eq!(
        m.set(
            run,
            input(pane, "p0", "wrong-kind", json!({"kind":"band"})),
            now(0)
        )
        .unwrap_err(),
        Error::Limit
    );
    assert_eq!(m.usage().displays, 6);
    assert_eq!(
        m.list(run, pane, now(0))
            .unwrap()
            .iter()
            .map(|v| v.name().as_str())
            .collect::<Vec<_>>(),
        ["b0", "b1", "p0", "p1", "p2", "p3"]
    );
}

#[test]
fn global_and_owner_count_caps_reject_without_losing_current_entries() {
    let mut m = Model::new(id());
    let mut time = 0;
    for _ in 0..4 {
        let run = owner(&mut m, false);
        for n in 0..16 {
            time += 100;
            m.set(
                run,
                input(id(), &format!("n{n}"), "x", json!({})),
                now(time),
            )
            .unwrap();
        }
        assert_eq!(
            m.set(run, input(id(), "extra", "x", json!({})), now(time))
                .unwrap_err(),
            Error::Limit
        );
    }
    let run = owner(&mut m, false);
    assert_eq!(
        m.set(run, input(id(), "extra", "x", json!({})), now(time))
            .unwrap_err(),
        Error::Limit
    );
    assert_eq!(m.usage().displays, 64);
    assert_eq!(m.usage().bytes, 64);
}

#[test]
fn owner_byte_cap_counts_utf8_and_replacement_excludes_the_old_body() {
    let mut m = Model::new(id());
    let run = owner(&mut m, false);
    let content = "界".repeat(limits::CONTENT_BYTES / 3) + "aa";
    assert_eq!(content.len(), limits::CONTENT_BYTES);
    let mut first = None;
    for _ in 0..4 {
        let pane = id();
        let value = m
            .set(run, input(pane, "x", &content, json!({})), now(0))
            .unwrap();
        first.get_or_insert(value);
    }
    assert_eq!(m.usage().bytes, limits::OWNER_BYTES);
    assert_eq!(
        m.set(run, input(id(), "extra", "a", json!({})), now(0))
            .unwrap_err(),
        Error::Limit
    );
    let first = first.unwrap();
    m.set(
        run,
        input(first.target().pane(), "x", &content, json!({})),
        now(1000),
    )
    .unwrap();
    m.set(
        run,
        input(first.target().pane(), "x", "", json!({})),
        now(1000),
    )
    .unwrap();
    m.set(run, input(id(), "extra", "a", json!({})), now(1001))
        .unwrap();
    assert_eq!(m.usage().bytes, 3 * limits::CONTENT_BYTES + 1);
}

#[test]
fn global_byte_cap_is_independent_of_owner_caps() {
    let mut m = Model::new(id());
    let content = "x".repeat(limits::CONTENT_BYTES);
    for _ in 0..4 {
        let run = owner(&mut m, false);
        for _ in 0..4 {
            m.set(run, input(id(), "x", &content, json!({})), now(0))
                .unwrap();
        }
    }
    let run = owner(&mut m, false);
    assert_eq!(m.usage().bytes, limits::SERVER_BYTES);
    assert_eq!(
        m.set(run, input(id(), "extra", "a", json!({})), now(0))
            .unwrap_err(),
        Error::Limit
    );
    m.set(run, input(id(), "empty", "", json!({})), now(0))
        .unwrap();
    assert_eq!(m.usage().bytes, limits::SERVER_BYTES);
    assert_eq!(m.usage().displays, 17);
}

#[test]
fn ttl_uses_monotonic_time_and_hides_expired_bodies_before_sweep() {
    let mut m = Model::new(id());
    let run = owner(&mut m, false);
    let pane = id();
    let meta = m
        .set(run, input(pane, "x", "ttl", json!({"ttlMs":1000})), now(10))
        .unwrap();
    assert_eq!(meta.expires_at_ms(), Some(1_001_010));
    assert_eq!(m.next_deadline(), Some(1010));
    assert!(
        m.observe(meta.target(), Now::new(1009, 9_000_000).unwrap())
            .is_ok()
    );
    assert_eq!(
        m.observe(meta.target(), Now::new(1010, 1).unwrap())
            .unwrap_err(),
        Error::NotFound
    );
    assert!(m.list(run, pane, now(1010)).unwrap().is_empty());
    assert_eq!(m.usage().displays, 1);
    let closed = m.expire(Now::new(1010, 1).unwrap()).unwrap();
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].reason(), ClosedReason::Ttl);
    assert_eq!(closed[0].at_ms(), 1);
    assert!(m.expire(now(1011)).unwrap().is_empty());
    assert_eq!(m.next_deadline(), None);
    assert_eq!(m.usage().bytes, 0);
}

#[test]
fn time_overflow_and_backwards_mutation_leave_state_untouched() {
    let mut m = Model::new(id());
    let run = owner(&mut m, false);
    let pane = id();
    let meta = m
        .set(run, input(pane, "x", "kept", json!({})), now(10))
        .unwrap();
    for time in [
        Now::new(u64::MAX, 1).unwrap(),
        Now::new(11, 253_402_300_799_999).unwrap(),
    ] {
        assert_eq!(
            m.set(run, input(pane, "x", "lost", json!({"ttlMs":1000})), time)
                .unwrap_err(),
            Error::Limit
        );
    }
    assert_eq!(
        m.close(run, Close::All { pane }, now(9)).unwrap_err(),
        Error::Invalid
    );
    assert_eq!(
        m.set_script_policy(true, now(9)).unwrap_err(),
        Error::Invalid
    );
    assert_eq!(
        m.observe(meta.target(), now(10))
            .unwrap()
            .content()
            .as_str(),
        "kept"
    );
    assert_eq!(Now::new(0, 253_402_300_800_000), Err(Error::Limit));
}

#[test]
fn script_requires_both_permissions_and_policy_off_reclaims_only_scripts() {
    let mut m = Model::new(id());
    let allowed = owner(&mut m, true);
    let denied = owner(&mut m, false);
    let pane = id();
    assert!(!m.script_enabled());
    assert_eq!(
        m.set(
            allowed,
            input(
                pane,
                "script",
                "script-secret",
                json!({"format":"script-html"})
            ),
            now(0)
        )
        .unwrap_err(),
        Error::ScriptDisabled
    );
    m.set_script_policy(true, now(0)).unwrap();
    assert_eq!(
        m.set(
            denied,
            input(pane, "denied", "x", json!({"format":"script-html"})),
            now(0)
        )
        .unwrap_err(),
        Error::Unsupported
    );
    let script = m
        .set(
            allowed,
            input(
                pane,
                "script",
                "script-secret",
                json!({"format":"script-html"}),
            ),
            now(0),
        )
        .unwrap();
    let text = m
        .set(allowed, input(pane, "text", "kept", json!({})), now(0))
        .unwrap();
    let held = m.observe(script.target(), now(0)).unwrap();
    let closed = m.set_script_policy(false, now(1)).unwrap();
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].reason(), ClosedReason::ScriptDisabled);
    assert_eq!(
        m.observe(script.target(), now(1)).unwrap_err(),
        Error::NotFound
    );
    assert!(m.observe(text.target(), now(1)).is_ok());
    assert_eq!(m.usage().bytes, 4);
    assert_eq!(held.content().as_str(), "script-secret");
    assert!(!format!("{closed:?}").contains("script-secret"));
    m.set_script_policy(true, now(2)).unwrap();
    assert_eq!(
        m.observe(script.target(), now(2)).unwrap_err(),
        Error::NotFound
    );
}

#[test]
fn scope_pane_and_run_cleanup_release_only_the_selected_owners() {
    let mut m = Model::new(id());
    let a = owner(&mut m, false);
    let b = owner(&mut m, false);
    let p = id();
    let q = id();
    m.set(a, input(p, "a", "x", json!({})), now(0)).unwrap();
    m.set(b, input(p, "b", "x", json!({})), now(0)).unwrap();
    m.set(a, input(q, "a", "x", json!({})), now(0)).unwrap();
    let closed = m.close_owner_pane(a, p, now(1)).unwrap();
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].reason(), ClosedReason::OutOfScope);
    assert_eq!(m.list(b, p, now(1)).unwrap().len(), 1);
    let closed = m.close_missing_panes(&BTreeSet::from([p]), now(2)).unwrap();
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].reason(), ClosedReason::PaneClosed);
    assert!(m.owner(a).is_some());
    let closed = m.close_owner(b, now(3)).unwrap();
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].reason(), ClosedReason::RunStopped);
    assert!(m.owner(b).is_none());
    assert_eq!(m.usage().bytes, 0);
    assert_eq!(m.usage().owners, 1);
}

#[test]
fn pane_owner_has_one_live_target_and_keeps_extension_names_and_roles_distinct() {
    let mut model = Model::new(id());
    let extension = owner(&mut model, false);
    let (pane_a, pane_b, run_a, run_b) = (id(), id(), id(), id());
    assert!(
        model
            .register_owner(Owner::pane(run_a, pane_a).unwrap())
            .unwrap()
    );
    assert!(
        model
            .register_owner(Owner::pane(run_b, pane_b).unwrap())
            .unwrap()
    );
    assert_eq!(
        model.register_owner(Owner::pane(run_a, pane_b).unwrap()),
        Err(Error::Conflict)
    );
    assert_eq!(
        Owner::new(id(), "fake-pane", Scope::Pane, false),
        Err(Error::Invalid)
    );

    let extension_panel = model
        .set(
            extension,
            input(pane_a, "extension", "existing", json!({})),
            now(0),
        )
        .unwrap();
    let left = model
        .set(run_a, input(pane_a, "status", "left", json!({})), now(1))
        .unwrap();
    let right = model
        .set(run_b, input(pane_b, "status", "right", json!({})), now(2))
        .unwrap();
    assert_ne!(left.target().id(), right.target().id());
    assert_eq!(
        serde_json::to_value(left.owner()).unwrap(),
        json!({"run_id":run_a,"scope":"pane"})
    );
    assert_eq!(
        serde_json::to_value(extension_panel.owner()).unwrap(),
        json!({
            "run_id":extension,"scope":"user","extension_id":"extension"
        })
    );
    assert_eq!(left.owner().extension_id(), None);
    assert_eq!(extension_panel.owner().extension_id(), Some("extension"));

    assert_eq!(
        model
            .set(
                run_a,
                input(pane_a, "extension", "overwrite", json!({})),
                now(3)
            )
            .unwrap_err(),
        Error::Conflict
    );
    assert_eq!(
        model
            .set(
                run_a,
                input(pane_b, "intrusion", "never", json!({})),
                now(3)
            )
            .unwrap_err(),
        Error::NotFound
    );
    assert_eq!(
        model.list(run_a, pane_b, now(3)).unwrap_err(),
        Error::NotFound
    );
    assert_eq!(
        model
            .close(run_a, Close::All { pane: pane_b }, now(3))
            .unwrap_err(),
        Error::NotFound
    );
    let replacement = model
        .set(run_a, input(pane_a, "status", "fresh", json!({})), now(3))
        .unwrap();
    assert_eq!(replacement.target().id(), left.target().id());
    assert_ne!(replacement.target().version(), left.target().version());
    assert_eq!(
        model.close_owner(run_a, now(4)).unwrap()[0]
            .metadata()
            .target(),
        replacement.target()
    );
    assert_eq!(
        model.observe(replacement.target(), now(4)).unwrap_err(),
        Error::NotFound
    );
    assert!(model.observe(right.target(), now(4)).is_ok());
    assert!(model.observe(extension_panel.target(), now(4)).is_ok());

    let script = || {
        input(
            pane_b,
            "script",
            "<script></script>",
            json!({"format":"script-html"}),
        )
    };
    assert_eq!(
        model.set(run_b, script(), now(5)).unwrap_err(),
        Error::ScriptDisabled
    );
    model.set_script_policy(true, now(5)).unwrap();
    assert_eq!(
        model.set(extension, script(), now(6)).unwrap_err(),
        Error::Unsupported
    );
    let enabled = model.set(run_b, script(), now(6)).unwrap();
    assert_eq!(
        model.set_script_policy(false, now(7)).unwrap()[0]
            .metadata()
            .target(),
        enabled.target()
    );
    assert!(model.observe(right.target(), now(7)).is_ok());
}

#[test]
fn author_placement_survives_metadata_and_updates_without_changing_identity() {
    let mut m = Model::new(id());
    let run = owner(&mut m, false);
    let pane = id();
    let first = m
        .set(run, input(pane, "x", "a", json!({"dock":"left"})), now(0))
        .unwrap();
    assert_eq!(serde_json::to_value(&first).unwrap()["dock"], "left");
    let second = m
        .set(run, input(pane, "x", "b", json!({"dock":"float"})), now(1))
        .unwrap();
    assert_eq!(first.target().id(), second.target().id());
    assert_eq!(serde_json::to_value(&second).unwrap()["dock"], "float");
    let third = m
        .set(run, input(pane, "x", "c", json!({})), now(2))
        .unwrap();
    assert!(serde_json::to_value(&third).unwrap().get("dock").is_none());
}
