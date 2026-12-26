use super::*;
use crate::{
    MAX_DOCUMENT_BYTES,
    graph_layout::{Member, Point, Positions, Top, fill_positions},
};
use serde_json::{Value, json};

fn id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}

fn terminals() -> HashSet<Uuid> {
    [id(1), id(2), id(3)].into()
}

fn trigger(prompt: &str, output_lines: Option<u16>) -> Value {
    json!({"kind":"trigger","on":"done","prompt":prompt,"output_lines":output_lines,"when_busy":"wait"})
}

fn approval(lines: u16) -> Value {
    json!({"kind":"approval","mode":"notify","output_lines":lines})
}

fn add(from: Uuid, to: Uuid, rule: Value) -> Value {
    json!({"op":"add","from":from,"to":to,"rule":rule,"limit":10})
}

fn move_node(pane: Uuid, x: f64, y: f64) -> Value {
    json!({"op":"move_node","pane_id":pane,"x":x,"y":y})
}

fn patch(revision: u64, operations: &[Value]) -> Patch {
    serde_json::from_value(json!({"base_revision":revision,"operations":operations})).unwrap()
}

#[test]
fn lineage_adds_both_default_lines_in_one_revision() {
    let terminals = terminals();
    let app = id(5);
    let mut nodes = terminals.clone();
    nodes.insert(app);
    let (current, _) = Document::default()
        .apply_for_nodes(
            patch(
                0,
                &[
                    move_node(app, 40.0, 80.0),
                    json!({"op":"pause_all","paused":true}),
                ],
            ),
            &terminals,
            &nodes,
        )
        .unwrap();
    let (next, bytes) = current
        .apply_lineage(id(1), id(2), &terminals, &nodes)
        .unwrap()
        .unwrap();
    assert_eq!(next.revision(), 2);
    assert_eq!(Document::parse(&bytes), Ok(next.clone()));
    assert_eq!(next.positions, current.positions);
    assert!(next.paused);
    assert_eq!(next.links.len(), 2);
    for link in &next.links {
        assert_eq!(
            (link.from, link.to, link.limit),
            (Endpoint::Local(id(1)), Endpoint::Local(id(2)), 10)
        );
    }
    assert_eq!(next.links[0].rule, Rule::Supervise {});
    assert_eq!(
        next.links[1].rule,
        Rule::Approval {
            mode: ApprovalMode::Notify,
            output_lines: 40,
        }
    );
    assert_eq!(
        next.apply_lineage(id(1), id(2), &terminals, &nodes),
        Ok(None)
    );
}

#[test]
fn lineage_preserves_an_existing_parent_and_an_inverse_line_by_kind() {
    let terminals = terminals();
    let (manual, _) = Document::default()
        .apply(
            patch(
                0,
                &[
                    add(id(1), id(3), json!({"kind":"supervise"})),
                    add(id(2), id(1), approval(7)),
                ],
            ),
            &terminals,
        )
        .unwrap();
    assert_eq!(
        manual.apply_lineage(id(1), id(2), &terminals, &terminals),
        Ok(None)
    );
    let (partial, _) = Document::default()
        .apply(patch(0, &[add(id(2), id(1), approval(7))]), &terminals)
        .unwrap();
    let (next, _) = partial
        .apply_lineage(id(1), id(2), &terminals, &terminals)
        .unwrap()
        .unwrap();
    assert_eq!(next.links[0], partial.links[0]);
    assert_eq!(next.links[1].rule, Rule::Supervise {});
    assert_eq!(
        (next.links[1].from, next.links[1].to),
        (Endpoint::Local(id(1)), Endpoint::Local(id(2)))
    );
    assert_eq!(
        next.apply_lineage(id(1), id(5), &terminals, &terminals),
        Ok(None)
    );
    assert_eq!(
        next.apply_lineage(id(1), id(1), &terminals, &terminals),
        Ok(None)
    );
}

#[test]
fn lineage_does_not_use_the_last_available_link_for_a_two_line_plan() {
    let mut terminals = terminals();
    let mut full = Document::default();
    let rule = Rule::Trigger {
        on: Transition::Done,
        prompt: "complete".into(),
        output_lines: None,
        when_busy: Busy::Wait,
    };
    for index in 0..MAX_LINKS - 1 {
        let from = id(10 + (index / 23) as u128);
        let to = id(40 + (index % 23) as u128);
        terminals.extend([from, to]);
        full.links.push(Link {
            id: id(1000 + index as u128),
            from: Endpoint::Local(from),
            to: Endpoint::Local(to),
            rule: rule.clone(),
            limit: 1,
            paused: false,
            usage: Usage::default(),
        });
    }
    full.validate().unwrap();
    assert_eq!(
        full.apply_lineage(id(1), id(2), &terminals, &terminals),
        Err(Error::Limit)
    );
    assert_eq!(full.revision(), 0);
    assert_eq!(full.links.len(), MAX_LINKS - 1);
}

#[test]
fn positions_round_trip_separately_from_links_and_preserve_unedited_nodes() {
    let (terminal, peer, app) = (id(1), id(2), id(9));
    let terminals = HashSet::from([terminal, peer]);
    let nodes = HashSet::from([terminal, peer, app]);
    let initial = Document::default();
    let (saved, bytes) = initial
        .apply_for_nodes(
            patch(
                0,
                &[
                    move_node(app, -1_000_000.0, 1_000_000.0),
                    add(terminal, peer, trigger("ship", None)),
                    move_node(terminal, -0.0, -25.125),
                ],
            ),
            &terminals,
            &nodes,
        )
        .unwrap();
    assert_eq!(Document::parse(&bytes), Ok(saved.clone()));
    let expected = json!({"revision":1,"positions":[
        {"pane_id":terminal,"x":0.0,"y":-25.125},
        {"pane_id":app,"x":-1_000_000.0,"y":1_000_000.0},
    ]});
    assert_eq!(
        serde_json::to_value(saved.layout(&nodes)).unwrap(),
        expected
    );
    let previous_links = serde_json::to_value(saved.view(&terminals)).unwrap();
    assert_eq!(previous_links.as_object().unwrap().len(), 3);

    let (moved, _) = saved
        .apply_for_nodes(
            patch(1, &[move_node(terminal, 3.5, -8.75)]),
            &terminals,
            &nodes,
        )
        .unwrap();
    let projection = serde_json::to_value(moved.layout(&nodes)).unwrap();
    assert_eq!(projection["positions"][1], expected["positions"][1]);
    assert_eq!(
        serde_json::to_value(moved.view(&terminals)).unwrap()["links"],
        previous_links["links"]
    );

    let (cleared, _) = moved
        .apply_for_nodes(
            patch(2, &[json!({"op":"clear_position","pane_id":terminal})]),
            &terminals,
            &nodes,
        )
        .unwrap();
    assert_eq!(
        serde_json::to_value(cleared.layout(&nodes)).unwrap()["positions"],
        json!([expected["positions"][1]])
    );
    assert_eq!(
        serde_json::to_value(cleared.layout(&terminals)).unwrap()["positions"],
        json!([])
    );
    let (pruned, _) = cleared
        .apply_for_nodes(
            patch(3, &[move_node(peer, 1.0, 2.0)]),
            &terminals,
            &terminals,
        )
        .unwrap();
    assert_eq!(pruned.positions.len(), 1);
    assert_eq!(pruned.positions[0].pane_id, peer);
}

#[test]
fn position_changes_reject_conflicts_duplicates_and_unknown_nodes_atomically() {
    let terminals = terminals();
    let (saved, _) = Document::default()
        .apply(patch(0, &[move_node(id(1), 1.0, 2.0)]), &terminals)
        .unwrap();
    let result = saved.apply(patch(0, &[move_node(id(2), 3.0, 4.0)]), &terminals);
    assert_eq!(result, Err(Error::Conflict));
    for invalid in [
        move_node(id(1), 10.0, 10.0),
        json!({"op":"clear_position","pane_id":id(1)}),
        move_node(id(99), 10.0, 10.0),
        move_node(Uuid::nil(), 3.0, 4.0),
    ] {
        let operations = [
            move_node(id(1), 5.0, 6.0),
            add(id(1), id(2), approval(5)),
            invalid,
        ];
        assert_eq!(
            saved.apply(patch(1, &operations), &terminals),
            Err(Error::Invalid)
        );
    }
    assert_eq!(saved.revision, 1);
    assert!(saved.links.is_empty());
    assert_eq!(
        serde_json::to_value(saved.layout(&terminals)).unwrap()["positions"][0]["x"],
        1.0
    );
}

#[test]
fn persisted_positions_reject_duplicate_ids_nonfinite_values_and_excess_rows() {
    let row = |pane_id, x| json!({"pane_id":pane_id,"x":x,"y":10.0});
    let parse = |positions: Vec<Value>| {
        Document::parse(
            &serde_json::to_vec(&json!({
                "schema_version":1,"revision":2,"paused":false,"links":[],"positions":positions,
            }))
            .unwrap(),
        )
    };
    assert_eq!(
        parse(vec![row(id(1), 1.0), row(id(1), 2.0)]),
        Err(Error::Invalid)
    );
    assert_eq!(parse(vec![row(Uuid::nil(), 1.0)]), Err(Error::Invalid));
    assert_eq!(parse(vec![row(id(1), f64::NAN)]), Err(Error::Invalid));
    assert_eq!(parse(vec![row(id(1), 1_000_000.25)]), Err(Error::Invalid));
    let rows: Vec<_> = (1..=crate::MAX_PANES as u128 + 1)
        .map(|n| row(id(n), 32.0))
        .collect();
    assert!(parse(rows[..crate::MAX_PANES].to_vec()).is_ok());
    assert_eq!(parse(rows), Err(Error::Limit));
    let sorted = parse(vec![row(id(2), 2.0), row(id(1), 1.0)]).unwrap();
    assert_eq!(sorted.positions[0].pane_id, id(1));
}

#[test]
fn whole_patch_is_published_once_and_round_trips_all_pause_fields() {
    let original = Document::default();
    let (document, bytes) = original
        .apply(
            patch(
                0,
                &[
                    add(id(1), id(2), trigger("{output}", Some(500))),
                    add(id(1), id(2), json!({"kind":"supervise"})),
                    add(id(1), id(3), approval(1)),
                    json!({"op":"pause_all","paused":true}),
                ],
            ),
            &terminals(),
        )
        .unwrap();
    assert_eq!(original, Document::default());
    assert_eq!(document.revision, 1);
    assert!(document.paused);
    let link = document.links[0].id;
    assert_eq!(link.get_version_num(), 4);
    assert_eq!(Document::parse(&bytes), Ok(document.clone()));
    let (next, bytes) = document
        .apply(
            patch(
                1,
                &[
                    json!({"op":"pause_link","id":link,"paused":true}),
                    json!({"op":"edit","id":link,"rule":trigger("next",None),"limit":100}),
                ],
            ),
            &terminals(),
        )
        .unwrap();
    assert_eq!(next.links[0].id, link);
    assert_eq!(
        (next.links[0].from, next.links[0].to),
        (Endpoint::Local(id(1)), Endpoint::Local(id(2)))
    );
    assert!(next.links[0].paused && next.paused);
    assert_eq!(Document::parse(&bytes), Ok(next));
}

#[test]
fn admission_rejects_invalid_individual_operations_and_leaves_source_unchanged() {
    let (document, _) = Document::default()
        .apply(patch(0, &[add(id(1), id(2), approval(1))]), &terminals())
        .unwrap();
    let link = document.links[0].id;
    let before = document.clone();
    let operation = |rule, limit| json!({"op":"edit","id":link,"rule":rule,"limit":limit});
    for edit in [
        add(id(1), id(1), approval(1)),
        add(id(1), id(4), approval(1)),
        add(id(1), id(2), trigger(" \n {output} \t ", None)),
        add(id(1), id(3), trigger("x", Some(0))),
        add(id(1), id(3), trigger("x", Some(501))),
        operation(approval(501), 10),
        operation(approval(1), 0),
        operation(approval(1), 101),
        operation(trigger("x", None), 10),
    ] {
        let ops = [
            json!({"op":"pause_all","paused":true}),
            edit,
            json!({"op":"remove","id":link}),
        ];
        assert_eq!(
            document.apply(patch(1, &ops), &terminals()),
            Err(Error::Invalid)
        );
    }
    // Endpoint identity is rejected while decoding, before an update exists.
    assert!(
        serde_json::from_value::<Patch>(json!({
            "base_revision": 1,
            "operations": [
                {"op":"pause_all","paused":true},
                add(id(1), Uuid::nil(), approval(1)),
                {"op":"remove","id":link},
            ],
        }))
        .is_err()
    );
    assert_eq!(document, before);
    assert_eq!(
        document.apply(patch(0, &[json!({"op":"remove","id":link})]), &terminals()),
        Err(Error::Conflict)
    );
    assert_eq!(
        document.apply(
            patch(1, &[json!({"op":"remove","id":id(88)})]),
            &terminals()
        ),
        Err(Error::MissingLink)
    );
}

#[test]
fn duplicate_directions_and_distinct_supervisors_are_final_state_constraints() {
    let original = Document::default();
    let supervise = json!({"kind":"supervise"});
    for (rule, parallel_to) in [
        (trigger("hello", None), id(2)),
        (supervise.clone(), id(3)),
        (approval(20), id(3)),
    ] {
        let ops = [
            add(id(1), id(2), rule.clone()),
            add(id(1), parallel_to, rule),
        ];
        assert_eq!(
            original.apply(patch(0, &ops), &terminals()),
            Err(Error::Invalid)
        );
    }
    let (first, _) = original
        .apply(
            patch(0, &[add(id(1), id(2), supervise.clone())]),
            &terminals(),
        )
        .unwrap();
    let (replacement, _) = first
        .apply(
            patch(
                1,
                &[
                    add(id(1), id(3), supervise),
                    json!({"op":"remove","id":first.links[0].id}),
                ],
            ),
            &terminals(),
        )
        .unwrap();
    assert_eq!(replacement.links[0].to, Endpoint::Local(id(3)));
    assert_ne!(replacement.links[0].id, first.links[0].id);
}

#[test]
fn closed_panes_hide_both_link_directions_and_next_write_prunes_them() {
    let (document, bytes) = Document::default()
        .apply(
            patch(
                0,
                &[
                    add(id(1), id(2), approval(10)),
                    add(id(2), id(3), approval(10)),
                    add(id(1), id(3), trigger("keep", None)),
                ],
            ),
            &terminals(),
        )
        .unwrap();
    let current = [id(1), id(3), id(9)].into();
    let restored = Document::parse(&bytes).unwrap();
    let view = restored.view(&current);
    assert_eq!(view.revision, 1);
    assert_eq!(view.links, vec![&document.links[2]]);
    let (updated, saved) = restored
        .apply(
            patch(1, &[json!({"op":"pause_all","paused":true})]),
            &current,
        )
        .unwrap();
    assert_eq!(updated.links, vec![document.links[2].clone()]);
    assert_eq!(Document::parse(&saved), Ok(updated));
}

#[test]
fn strict_shape_budget_and_safe_revision_apply_to_disk_and_edits() {
    let original = Document::default();
    let mut bad_rule = trigger("x", None);
    bad_rule.as_object_mut().unwrap().remove("output_lines");
    for rule in [bad_rule, json!({"kind":"supervise","mode":"notify"})] {
        let operation = add(id(1), id(2), rule);
        let value = json!({"base_revision":0,"operations":[operation]});
        assert!(serde_json::from_value::<Patch>(value).is_err());
    }
    for broken in [
        json!({"schema_version":0,"revision":0,"paused":false,"links":[]}),
        json!({"schema_version":1,"revision":MAX_REVISION+1,"paused":false,"links":[]}),
        json!({"schema_version":1,"revision":0,"paused":false,"links":[],"unknown":true}),
    ] {
        assert_eq!(
            Document::parse(&serde_json::to_vec(&broken).unwrap()),
            Err(Error::Invalid)
        );
    }
    let pause = json!({"op":"pause_all","paused":true});
    assert_eq!(
        original.apply(patch(0, &[]), &terminals()),
        Err(Error::Limit)
    );
    assert_eq!(
        original.apply(patch(0, &vec![pause.clone(); MAX_OPERATIONS + 1]), &terminals()),
        Err(Error::Limit)
    );
    let last = Document {
        revision: MAX_REVISION - 1,
        ..original
    };
    let (max, _) = last
        .apply(patch(MAX_REVISION - 1, &[pause.clone()]), &terminals())
        .unwrap();
    assert_eq!(max.revision, MAX_REVISION);
    assert_eq!(
        max.apply(patch(MAX_REVISION, &[pause]), &terminals()),
        Err(Error::Limit)
    );
}

#[test]
fn prompt_bytes_and_escaped_document_bytes_have_separate_limits() {
    let original = Document::default();
    let prompt = "あ".repeat(MAX_PROMPT_BYTES / 3 + 1);
    assert_eq!(
        original.apply(
            patch(0, &[add(id(1), id(2), trigger(&prompt, None))]),
            &terminals()
        ),
        Err(Error::Limit)
    );
    let rule = Rule::Trigger {
        on: Transition::Done,
        prompt: "\"".repeat(MAX_PROMPT_BYTES),
        output_lines: None,
        when_busy: Busy::Skip,
    };
    let links: Vec<_> = (0..256)
        .map(|n| Link {
            id: id(2000 + n),
            from: Endpoint::Local(id(1000 + n)),
            to: Endpoint::Local(id(1)),
            rule: rule.clone(),
            limit: 1,
            paused: false,
            usage: Default::default(),
        })
        .collect();
    let oversized = Document { links, ..original };
    assert_eq!(oversized.validate(), Ok(()));
    assert_eq!(oversized.encode(), Err(Error::Limit));
}

#[test]
fn line_budget_allows_512_distinct_links_and_refuses_the_next_one() {
    let terminals: HashSet<_> = (1..=64).map(id).collect();
    let rule = trigger("ready", None);
    let mut document = Document::default();
    for distance in 1..=8 {
        let operations: Vec<_> = (0..64)
            .map(|index| add(id(index + 1), id((index + distance) % 64 + 1), rule.clone()))
            .collect();
        (document, _) = document
            .apply(patch(document.revision, &operations), &terminals)
            .unwrap();
    }
    assert_eq!(document.view(&terminals).links.len(), 512);
    assert_eq!(
        document.apply(patch(8, &[add(id(1), id(10), rule)]), &terminals),
        Err(Error::Limit)
    );
}

#[test]
fn observation_scope_uses_only_unpaused_executable_links_with_live_endpoints() {
    let present = terminals();
    let (doc, _) = Document::default()
        .apply(
            patch(
                0,
                &[
                    add(id(1), id(2), trigger("続けて", None)),
                    add(id(1), id(2), approval(40)),
                    add(id(2), id(3), json!({"kind":"supervise"})),
                ],
            ),
            &present,
        )
        .unwrap();
    let expected = HashSet::from([id(1), id(2)]);
    assert_eq!(doc.view(&present).observation_panes(), expected);
    assert!(
        doc.view(&HashSet::from([id(1), id(3)]))
            .observation_panes()
            .is_empty()
    );

    let (trigger_only, _) = doc
        .apply(
            patch(
                1,
                &[json!({"op":"pause_link","id":doc.links[1].id,"paused":true})],
            ),
            &present,
        )
        .unwrap();
    assert_eq!(trigger_only.view(&present).observation_panes(), expected);

    let (one, _) = doc
        .apply(
            patch(
                1,
                &[json!({"op":"pause_link","id":doc.links[0].id,"paused":true})],
            ),
            &present,
        )
        .unwrap();
    assert_eq!(one.view(&present).observation_panes(), expected);
    let (all, _) = one
        .apply(
            patch(2, &[json!({"op":"pause_all","paused":true})]),
            &present,
        )
        .unwrap();
    assert!(all.view(&present).observation_panes().is_empty());
    let (only_supervise, _) = all
        .apply(
            patch(
                3,
                &[
                    json!({"op":"pause_all","paused":false}),
                    json!({"op":"pause_link","id":doc.links[1].id,"paused":true}),
                ],
            ),
            &present,
        )
        .unwrap();
    assert!(only_supervise.view(&present).observation_panes().is_empty());
}

#[test]
fn supervision_groups_only_current_links_and_include_paused_members() {
    let present = HashSet::from([id(1), id(2), id(3), id(4), id(5)]);
    let rule = json!({"kind":"supervise"});
    let (document, _) = Document::default()
        .apply(
            patch(
                0,
                &[
                    add(id(2), id(3), rule.clone()),
                    add(id(1), id(3), rule.clone()),
                    add(id(3), id(4), rule),
                    add(id(4), id(5), approval(40)),
                ],
            ),
            &present,
        )
        .unwrap();
    let [two, one, three, _] = document.links.as_slice() else {
        panic!("expected four links")
    };
    let pause = |link: &Link| json!({"op":"pause_link","id":link.id,"paused":true});
    let (partial, _) = document.apply(patch(1, &[pause(one)]), &present).unwrap();
    let groups = partial.view(&present).supervision_groups();
    assert_eq!(
        groups.keys().copied().collect::<Vec<_>>(),
        [Endpoint::Local(id(3)), Endpoint::Local(id(4))]
    );
    assert_eq!(
        groups[&Endpoint::Local(id(3))]
            .members()
            .iter()
            .map(|(&pane, &link)| (pane, link))
            .collect::<Vec<_>>(),
        [
            (Endpoint::Local(id(1)), one.id),
            (Endpoint::Local(id(2)), two.id)
        ]
    );
    assert!(!groups[&Endpoint::Local(id(3))].paused());
    assert_eq!(
        groups[&Endpoint::Local(id(4))]
            .members()
            .get(&Endpoint::Local(id(3))),
        Some(&three.id)
    );

    let (all, _) = partial.apply(patch(2, &[pause(two)]), &present).unwrap();
    let groups = all.view(&present).supervision_groups();
    assert!(groups[&Endpoint::Local(id(3))].paused());
    assert!(!groups[&Endpoint::Local(id(4))].paused());
    let (global, _) = partial
        .apply(
            patch(2, &[json!({"op":"pause_all","paused":true})]),
            &present,
        )
        .unwrap();
    assert!(
        global
            .view(&present)
            .supervision_groups()
            .values()
            .all(supervision::Group::paused)
    );

    let remaining = HashSet::from([id(2), id(3)]);
    let groups = partial.view(&remaining).supervision_groups();
    assert_eq!(groups.len(), 1);
    assert_eq!(
        groups[&Endpoint::Local(id(3))].members(),
        &[(Endpoint::Local(id(2)), two.id)].into()
    );
}

#[test]
fn completion_slot_is_durable_without_a_configuration_revision_or_new_public_fields() {
    let terms = terminals();
    let (document, _) = Document::default()
        .apply(
            patch(
                0,
                &[json!({"op":"add","from":id(1),"to":id(2),
                "rule":trigger("run", None),"limit":1})],
            ),
            &terms,
        )
        .unwrap();
    let identity = document.view(&terms).triggers().next().unwrap().identity();
    assert_eq!(document.screen_links(&terms)[0].used, 0);
    let (charged, bytes, reservation) = document
        .reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms)
        .unwrap();
    let reopened = Document::parse(&bytes).unwrap();
    assert_eq!(reopened, charged);
    assert_eq!(reopened.revision, document.revision);
    let compact = serde_json::to_value(reopened.screen_links(&terms)).unwrap();
    assert_eq!(
        compact[0],
        json!({"id":identity.id,"from":identity.from,"to":identity.to,
        "kind":"trigger","paused":true,"used":1,"limit":1})
    );
    assert_eq!(
        reopened
            .view(&terms)
            .triggers()
            .next()
            .unwrap()
            .used_slots(),
        1
    );
    assert_eq!(
        reopened.reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms),
        Err(Error::Limit)
    );
    let public = serde_json::to_value(reopened.view(&terms)).unwrap();
    assert_eq!(
        public,
        json!({"revision":1,"paused":false,"links":[{
            "id":identity.id,"from":identity.from,"to":identity.to,"rule":trigger("run",None),
            "limit":1,"paused":true,"used":1,"user_paused":false,"limit_reached":true,
        }]}),
    );
    // Reaching the limit suppresses new preparations. The exact slot remains
    // valid for the in-flight attempt and can be refunded once if unwritten.
    assert!(!reopened.links[0].paused);
    let (refunded, bytes) = reopened.release_unwritten(reservation).unwrap().unwrap();
    assert_eq!(refunded.revision, document.revision);
    assert_eq!(refunded.screen_links(&terms)[0].used, 0);
    assert_eq!(Document::parse(&bytes), Ok(refunded.clone()));
    assert_eq!(refunded, document);
    assert_eq!(refunded.release_unwritten(reservation), Ok(None));
}

#[test]
fn completion_count_survives_edit_pause_and_reopen_until_explicit_link_resume() {
    let terms = terminals();
    let (document, _) = Document::default()
        .apply(
            patch(0, &[add(id(1), id(2), trigger("original", None))]),
            &terms,
        )
        .unwrap();
    let identity = document.view(&terms).triggers().next().unwrap().identity();
    let (first, _, older) = document
        .reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms)
        .unwrap();
    let (charged, _, reserved) = first
        .reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms)
        .unwrap();
    assert_eq!(charged.release_unwritten(older), Ok(None));
    let (edited, bytes) = charged
        .apply(
            patch(
                1,
                &[
                    json!({"op":"pause_all","paused":true}),
                    json!({"op":"edit","id":identity.id,"rule":trigger("new",None),"limit":2}),
                ],
            ),
            &terms,
        )
        .unwrap();
    let reopened = Document::parse(&bytes).unwrap();
    assert_eq!(reopened, edited);
    assert_eq!(reopened.links[0].usage.used, 2);
    assert_eq!(
        reopened.reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms),
        Err(Error::Conflict)
    );
    let (unpaused, _) = reopened
        .apply(
            patch(2, &[json!({"op":"pause_all","paused":false})]),
            &terms,
        )
        .unwrap();
    assert_eq!(
        unpaused.reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms),
        Err(Error::Limit)
    );
    let (refunded, _) = unpaused.release_unwritten(reserved).unwrap().unwrap();
    assert_eq!(refunded.links[0].usage.used, 1);
    let (resumed, bytes) = unpaused
        .apply(
            patch(
                3,
                &[json!({"op":"pause_link","id":identity.id,"paused":false})],
            ),
            &terms,
        )
        .unwrap();
    assert_eq!(Document::parse(&bytes), Ok(resumed.clone()));
    assert_eq!(resumed.links[0].usage.used, 0);
    let (newly_charged, _, newer) = resumed
        .reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms)
        .unwrap();
    assert_ne!(newer, reserved);
    assert_eq!(newly_charged.release_unwritten(reserved), Ok(None));
    assert_eq!(newly_charged.links[0].usage.used, 1);
}

#[test]
fn reservation_rechecks_rule_identity_and_current_terminal_scope() {
    let terms = terminals();
    let (document, _) = Document::default()
        .apply(
            patch(
                0,
                &[
                    add(id(1), id(2), trigger("run", None)),
                    add(id(1), id(3), approval(2)),
                ],
            ),
            &terms,
        )
        .unwrap();
    let rules = document.view(&terms);
    let mut identities = rules.triggers().map(|rule| rule.identity());
    let done = identities.next().unwrap();
    let approval = identities.next().unwrap();
    assert_eq!(
        document.reserve_delivery(approval, trigger::DeliveryKind::Completion, &terms),
        Err(Error::Conflict)
    );
    assert_eq!(
        document.reserve_delivery(
            trigger::LinkIdentity {
                to: Endpoint::Local(id(3)),
                ..done
            },
            trigger::DeliveryKind::Completion,
            &terms
        ),
        Err(Error::Conflict)
    );
    assert_eq!(
        document.reserve_delivery(done, trigger::DeliveryKind::Completion, &[id(1)].into()),
        Err(Error::Conflict)
    );
    let (paused, _) = document
        .apply(
            patch(1, &[json!({"op":"pause_link","id":done.id,"paused":true})]),
            &terms,
        )
        .unwrap();
    assert_eq!(
        paused.reserve_delivery(done, trigger::DeliveryKind::Completion, &terms),
        Err(Error::Conflict)
    );

    let (charged, bytes, _) = document
        .reserve_delivery(done, trigger::DeliveryKind::Completion, &terms)
        .unwrap();
    assert_eq!(charged.links[0].usage.used, 1);
    let mut corrupt: Value = serde_json::from_slice(&bytes).unwrap();
    corrupt["links"][0]["usage"]["used"] = json!(0);
    assert_eq!(
        Document::parse(&serde_json::to_vec(&corrupt).unwrap()),
        Err(Error::Invalid)
    );
}

#[test]
fn approval_reservations_require_the_current_supported_delivery_kind() {
    use trigger::DeliveryKind::{ApprovalDelegation, ApprovalNotice, ApprovalTrigger, Completion};
    let terms = terminals();
    let blocked = json!({
        "kind":"trigger","on":"blocked","prompt":"check {output}",
        "output_lines":1,"when_busy":"wait",
    });
    let delegate = json!({"kind":"approval","mode":"delegate","output_lines":2});
    let (document, _) = Document::default()
        .apply(
            patch(
                0,
                &[
                    add(id(1), id(2), blocked),
                    add(id(1), id(3), approval(3)),
                    add(id(2), id(3), delegate),
                ],
            ),
            &terms,
        )
        .unwrap();
    let view = document.view(&terms);
    let entries: Vec<_> = view.triggers().collect();
    assert_eq!(entries[0].delivery_kind(), Some(ApprovalTrigger));
    assert_eq!(entries[1].delivery_kind(), Some(ApprovalNotice));
    assert_eq!(entries[2].delivery_kind(), Some(ApprovalDelegation));
    let ids: Vec<_> = entries.iter().map(|link| link.identity()).collect();
    for (index, kind) in [
        (0, ApprovalTrigger),
        (1, ApprovalNotice),
        (2, ApprovalDelegation),
    ] {
        let (used, bytes, reservation) =
            document.reserve_delivery(ids[index], kind, &terms).unwrap();
        assert_eq!(used.links[index].usage.used, 1);
        assert_eq!(Document::parse(&bytes), Ok(used.clone()));
        assert_eq!(
            used.release_unwritten(reservation)
                .unwrap()
                .unwrap()
                .0
                .links[index]
                .usage
                .used,
            0
        );
    }
    assert_eq!(
        document.reserve_delivery(ids[0], Completion, &terms),
        Err(Error::Conflict)
    );
    assert_eq!(
        document.reserve_delivery(ids[1], ApprovalTrigger, &terms),
        Err(Error::Conflict)
    );
    assert_eq!(
        document.reserve_delivery(ids[2], ApprovalNotice, &terms),
        Err(Error::Conflict)
    );
    let (used, _, _) = document
        .reserve_delivery(ids[1], ApprovalNotice, &terms)
        .unwrap();
    let (edited, bytes) = used
        .apply(
            patch(
                1,
                &[json!({
                    "op":"edit","id":ids[1].id,"limit":1,
                    "rule":{"kind":"approval","mode":"delegate","output_lines":2}
                })],
            ),
            &terms,
        )
        .unwrap();
    let reopened = Document::parse(&bytes).unwrap();
    assert_eq!(reopened, edited);
    assert_eq!(reopened.links[1].usage.used, 1);
    assert_eq!(
        reopened.reserve_delivery(ids[1], ApprovalNotice, &terms),
        Err(Error::Conflict)
    );
    let (resumed, _) = reopened
        .apply(
            patch(
                2,
                &[json!({"op":"pause_link","id":ids[1].id,"paused":false})],
            ),
            &terms,
        )
        .unwrap();
    assert_eq!(resumed.links[1].usage.used, 0);
}

#[test]
fn setting_admission_leaves_room_for_all_reservations_near_the_document_limit() {
    let rule = Rule::Trigger {
        on: Transition::Done,
        prompt: "x".to_owned(),
        output_lines: None,
        when_busy: Busy::Skip,
    };
    let mut document = Document {
        links: (0..MAX_LINKS)
            .map(|n| Link {
                id: id(1000 + n as u128),
                from: Endpoint::Local(id(n as u128 + 2)),
                to: Endpoint::Local(id(1)),
                rule: rule.clone(),
                limit: MAX_EXECUTIONS,
                paused: false,
                usage: Usage::default(),
            })
            .collect(),
        ..Document::default()
    };
    let mut remaining = MAX_DOCUMENT_BYTES
        - document.usage_headroom()
        - serde_json::to_vec(&document).unwrap().len();
    for link in &mut document.links {
        let Rule::Trigger { prompt, .. } = &mut link.rule else {
            unreachable!()
        };
        let added = remaining.min(MAX_PROMPT_BYTES - prompt.len());
        prompt.push_str(&"x".repeat(added));
        remaining -= added;
    }
    assert_eq!(remaining, 0);
    let admitted = document.encode().unwrap();
    assert_eq!(
        admitted.len() + document.usage_headroom(),
        MAX_DOCUMENT_BYTES
    );
    assert_eq!(Document::parse(&admitted), Ok(document.clone()));

    let terms = (1..=MAX_LINKS as u128 + 1).map(id).collect();
    let position_over_budget = [
        json!({"op":"pause_all","paused":true}),
        move_node(id(1), 32.25, -41.125),
    ];
    assert_eq!(
        document.apply(patch(0, &position_over_budget), &terms),
        Err(Error::Limit)
    );
    assert!(document.positions.is_empty() && !document.paused);
    let local = [arrangement_workspace(1_999, &[1])];
    let missing = document.arrangement_input(&local).unwrap();
    assert_eq!(
        document.apply_arrangement(&local, fill_positions(&local, &missing)),
        Err(Error::Limit)
    );
    assert_eq!(document.revision, 0);
    assert!(document.automatic_positions.is_empty());
    let selected = document.view(&terms).triggers().next().unwrap().identity();
    let (charged, result, _) = document
        .reserve_delivery(selected, trigger::DeliveryKind::Completion, &terms)
        .unwrap();
    assert_eq!(Document::parse(&result), Ok(charged));
    for link in &mut document.links {
        let Rule::Trigger { prompt, .. } = &mut link.rule else {
            unreachable!()
        };
        if prompt.len() < MAX_PROMPT_BYTES {
            prompt.push('!');
            break;
        }
    }
    let raw = serde_json::to_vec(&document).unwrap();
    assert!(raw.len() < MAX_DOCUMENT_BYTES);
    assert_eq!(document.encode(), Err(Error::Limit));
    assert_eq!(Document::parse(&raw), Err(Error::Limit));

    let mut alias: Value = serde_json::from_slice(&raw).unwrap();
    alias["links"][0]["id"] = json!(document.links[0].id.simple().to_string());
    let short = serde_json::to_vec(&alias).unwrap();
    assert!(short.len() + document.usage_headroom() < MAX_DOCUMENT_BYTES);
    assert_eq!(Document::parse(&short), Err(Error::Limit));
}

#[test]
fn a_limit_notice_matches_only_the_current_charged_slot_and_present_endpoints() {
    let terms = terminals();
    let (document, _) = Document::default()
        .apply(
            patch(
                0,
                &[json!({"op":"add","from":id(1),"to":id(2),
                "rule":trigger("run",None),"limit":2})],
            ),
            &terms,
        )
        .unwrap();
    let identity = document.view(&terms).triggers().next().unwrap().identity();
    let (first, _, early) = document
        .reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms)
        .unwrap();
    assert_eq!(first.limit_for_reservation(early, &terms), None);
    let (charged, bytes, final_slot) = first
        .reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms)
        .unwrap();
    let paid = Document::parse(&bytes).unwrap();
    assert_eq!(paid, charged);
    assert_eq!(paid.limit_for_reservation(early, &terms), None);
    assert_eq!(paid.limit_for_reservation(final_slot, &terms), Some(2));
    assert_eq!(
        paid.limit_for_reservation(final_slot, &[identity.from.local().unwrap()].into()),
        None
    );
    for change in [
        json!({"op":"pause_all","paused":true}),
        json!({"op":"pause_link","id":identity.id,"paused":true}),
        json!({"op":"pause_link","id":identity.id,"paused":false}),
        json!({"op":"remove","id":identity.id}),
        json!({"op":"edit","id":identity.id,"rule":trigger("run",None),"limit":3}),
    ] {
        let (changed, _) = paid.apply(patch(1, &[change]), &terms).unwrap();
        assert_eq!(changed.limit_for_reservation(final_slot, &terms), None);
    }
    let (returned, _) = paid.release_unwritten(final_slot).unwrap().unwrap();
    assert_eq!(returned.limit_for_reservation(final_slot, &terms), None);
    let (second, _, replacement) = returned
        .reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms)
        .unwrap();
    assert_ne!(replacement, final_slot);
    assert_eq!(second.limit_for_reservation(final_slot, &terms), None);
    assert_eq!(second.limit_for_reservation(replacement, &terms), Some(2));
}

#[test]
fn lowering_a_limit_discounts_only_the_current_pending_slot() {
    let terms = terminals();
    let (document, _) = Document::default()
        .apply(
            patch(
                0,
                &[json!({"op":"add","from":id(1),"to":id(2),"rule":trigger("run",None),"limit":2})],
            ),
            &terms,
        )
        .unwrap();
    let identity = document.view(&terms).triggers().next().unwrap().identity();
    let (first, _, early) = document
        .reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms)
        .unwrap();
    let (last, _, pending) = first
        .reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms)
        .unwrap();
    let lower = || {
        patch(
            1,
            &[json!({
                "op":"edit","id":identity.id,"rule":trigger("run",None),"limit":1
            })],
        )
    };
    let (edited, _) = last.apply(lower(), &terms).unwrap();
    let reached = LoweredLimit {
        link_id: identity.id,
        limit: 1,
        awaiting: None,
    };
    assert_eq!(
        edited.lowered_limits_from(&last, &terms, Some(pending)),
        [reached]
    );
    // An old slot or a recovery with no in-flight delivery counts both saved uses.
    assert!(
        edited
            .lowered_limits_from(&last, &terms, Some(early))
            .is_empty()
    );
    assert!(edited.lowered_limits_from(&last, &terms, None).is_empty());

    let (edited, bytes) = first.apply(lower(), &terms).unwrap();
    assert_eq!(Document::parse(&bytes), Ok(edited.clone()));
    assert_eq!(edited.lowered_limits_from(&first, &terms, None), [reached]);
    assert_eq!(
        edited.lowered_limits_from(&first, &terms, Some(early)),
        [LoweredLimit {
            awaiting: Some(early),
            ..reached
        }]
    );
    assert_eq!(edited.limit_for_reservation(early, &terms), Some(1));
    let (refunded, _) = edited.release_unwritten(early).unwrap().unwrap();
    assert_eq!(refunded.limit_for_reservation(early, &terms), None);
    assert!(
        refunded
            .lowered_limits_from(&first, &terms, Some(early))
            .is_empty()
    );
    assert!(
        edited
            .lowered_limits_from(&first, &[id(1)].into(), None)
            .is_empty()
    );
}

#[test]
fn lowering_a_limit_only_uses_the_final_individual_settings() {
    let terms = terminals();
    let (document, _) = Document::default()
        .apply(patch(0, &[add(id(1), id(2), trigger("run", None))]), &terms)
        .unwrap();
    let identity = document.view(&terms).triggers().next().unwrap().identity();
    let (paid, _, pending) = document
        .reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms)
        .unwrap();
    let edit =
        |limit| json!({"op":"edit","id":identity.id,"rule":trigger("run",None),"limit":limit});
    let stop_all = json!({"op":"pause_all","paused":true});
    let stop_link = json!({"op":"pause_link","id":identity.id,"paused":true});
    let resume_link = json!({"op":"pause_link","id":identity.id,"paused":false});
    let (globally_stopped, _) = paid.apply(patch(1, &[edit(1), stop_all]), &terms).unwrap();
    assert_eq!(
        globally_stopped
            .lowered_limits_from(&paid, &terms, None)
            .len(),
        1
    );
    assert!(
        globally_stopped
            .lowered_limits_from(&paid, &terms, Some(pending))
            .is_empty()
    );

    for steps in [
        vec![edit(11)],
        vec![edit(10)],
        vec![edit(1), edit(2)],
        vec![edit(1), stop_link.clone()],
        vec![edit(1), resume_link],
        vec![edit(1), json!({"op":"remove","id":identity.id})],
    ] {
        let (edited, _) = paid.apply(patch(1, &steps), &terms).unwrap();
        assert!(
            edited.lowered_limits_from(&paid, &terms, None).is_empty(),
            "{steps:?}"
        );
    }

    let (already_stopped, _) = paid.apply(patch(1, &[stop_link]), &terms).unwrap();
    let (edited, _) = already_stopped.apply(patch(2, &[edit(1)]), &terms).unwrap();
    assert!(
        edited
            .lowered_limits_from(&already_stopped, &terms, None)
            .is_empty()
    );
    assert!(
        document
            .lowered_limits_from(&Document::default(), &terms, None)
            .is_empty()
    );
}

#[test]
fn the_limit_notice_accepts_the_same_line_across_a_global_pause_only() {
    let terms = terminals();
    let (document, _) = Document::default()
        .apply(
            patch(
                0,
                &[json!({"op":"add","from":id(1),"to":id(2),"rule":trigger("run",None),"limit":1})],
            ),
            &terms,
        )
        .unwrap();
    let identity = document.view(&terms).triggers().next().unwrap().identity();
    let (paid, _, _) = document
        .reserve_delivery(identity, trigger::DeliveryKind::Completion, &terms)
        .unwrap();
    let (globally_paused, _) = paid
        .apply(patch(1, &[json!({"op":"pause_all","paused":true})]), &terms)
        .unwrap();
    let (edited, _) = paid
        .apply(
            patch(
                1,
                &[json!({"op":"edit","id":identity.id,"rule":trigger("other",None),"limit":1})],
            ),
            &terms,
        )
        .unwrap();
    let before = paid.view(&terms);
    let globally_paused = globally_paused.view(&terms);
    let rule_changed = edited.view(&terms);
    let original = before.triggers().next().unwrap();
    let stopped = globally_paused.triggers().next().unwrap();
    let edited = rule_changed.triggers().next().unwrap();
    assert!(original.stopped_at_limit());
    assert!(stopped.stopped_at_limit());
    assert!(stopped.same_link_configuration(&original));
    assert!(!stopped.same_configuration(&original));
    assert!(!edited.same_link_configuration(&original));
}

fn arrangement_workspace(workspace: u128, panes: &[u128]) -> Top {
    Top::Workspace(Member {
        workspace_id: id(workspace),
        panes: panes.iter().copied().map(id).collect(),
    })
}

fn arrangement_points(points: &[(u128, f64, f64)]) -> Positions {
    points
        .iter()
        .map(|&(pane, x, y)| (id(pane), Point { x, y }))
        .collect()
}

#[test]
fn computed_positions_and_manual_lines_share_one_durable_revision() {
    let topology = [arrangement_workspace(99, &[1, 2])];
    let terminals = terminals();
    let (manual, _) = Document::default()
        .apply(
            patch(
                0,
                &[
                    move_node(id(1), 1000.625, 60.125),
                    add(id(1), id(2), trigger("run", None)),
                ],
            ),
            &terminals,
        )
        .unwrap();
    let before = manual.arrangement_input(&topology).unwrap();
    assert_eq!(before, arrangement_points(&[(1, 1000.625, 60.125)]));
    let computed = fill_positions(&topology, &before);
    let (combined, bytes) = manual
        .apply_arrangement(&topology, computed.clone())
        .unwrap()
        .unwrap();
    assert_eq!(combined.revision, 2);
    assert_eq!(combined.links, manual.links);
    assert_eq!(combined.positions, manual.positions);
    assert_eq!(combined.automatic_positions.len(), 1);
    assert_eq!(combined.automatic_positions[0].pane_id, id(2));

    let restored = Document::parse(&bytes).unwrap();
    assert_eq!(restored, combined);
    assert!(restored.arrangement_input(&topology).is_none());
    assert_eq!(restored.apply_arrangement(&topology, computed), Ok(None));
    assert_eq!(
        serde_json::to_value(restored.layout(&terminals)).unwrap(),
        json!({"revision":2,"positions":[{"pane_id":id(1),"x":1000.625,"y":60.125}]}),
    );
    let view = serde_json::to_value(restored.arrangement(&topology)).unwrap();
    assert_eq!(view["revision"], 2);
    assert_eq!(view["positions"][0]["pane_id"], json!(id(1)));
    assert_eq!(view["positions"][1]["pane_id"], json!(id(2)));
    assert_eq!(view["frames"][0]["workspace_id"], json!(id(99)));
    assert_eq!(view["worktree_frames"], json!([]));
    assert_eq!(view["unplaced"], json!([]));
}

#[test]
fn arrangement_projects_the_worktree_and_current_members_with_one_positioned_child() {
    let key = "a".repeat(43);
    let topology = [Top::Worktree {
        key: key.clone(),
        members: vec![
            Member {
                workspace_id: id(99),
                panes: vec![id(2)],
            },
            Member {
                workspace_id: id(98),
                panes: vec![id(1)],
            },
        ],
    }];
    let empty = Document::default();
    assert_eq!(
        serde_json::to_value(empty.arrangement(&topology)).unwrap()["worktree_frames"],
        json!([])
    );
    let (document, _) = empty
        .apply(patch(0, &[move_node(id(1), 40.0, 60.0)]), &terminals())
        .unwrap();
    let output = serde_json::to_value(document.arrangement(&topology)).unwrap();
    assert_eq!(
        output["worktree_frames"],
        json!([{
            "key": key, "workspace_ids": [id(99), id(98)], "x": 0.0, "y": -20.0, "width": 360.0, "height": 200.0,
        }])
    );
    assert_eq!(
        output["frames"],
        json!([{
            "workspace_id": id(98), "x": 20.0, "y": 20.0, "width": 320.0, "height": 140.0,
        }])
    );
    assert_eq!(output["unplaced"], json!([id(2)]));
}

#[test]
fn arrangement_moves_only_additional_scope_and_preserves_each_points_origin() {
    let before = [
        arrangement_workspace(1, &[11, 12]),
        arrangement_workspace(2, &[21, 22]),
        arrangement_workspace(3, &[31, 32]),
    ];
    let original = arrangement_points(&[
        (11, 40.0, 60.0),
        (12, 280.0, 60.0),
        (21, 520.0, 60.0),
        (22, 520.0, 420.0),
        (31, 40.0, 220.0),
        (32, 280.0, 220.0),
    ]);
    let ids = [id(11)].into();
    let (manual, _) = Document::default()
        .apply(patch(0, &[move_node(id(11), 40.0, 60.0)]), &ids)
        .unwrap();
    let (saved, _) = manual
        .apply_arrangement(&before, original.clone())
        .unwrap()
        .unwrap();
    let topology = [
        arrangement_workspace(1, &[11, 12, 13]),
        before[1].clone(),
        before[2].clone(),
    ];
    let (after, bytes) = saved
        .apply_arrangement(&topology, fill_positions(&topology, &original))
        .unwrap()
        .unwrap();
    assert_eq!(after.revision, 3);
    assert_eq!(after.positions.len(), 1);
    assert_eq!(after.positions[0].pane_id, id(11));
    assert_eq!(
        after.positions[0].point(),
        Point {
            x: -220.0,
            y: -60.0
        }
    );
    assert_eq!(after.automatic_positions[0].pane_id, id(12));
    assert_eq!(
        after.automatic_positions[0].point(),
        Point { x: 20.0, y: -60.0 }
    );
    assert_eq!(after.automatic_positions[1].pane_id, id(13));
    assert_eq!(
        after.automatic_positions[1].point(),
        Point { x: -220.0, y: 60.0 }
    );
    assert_eq!(
        &after.automatic_positions[2..],
        &saved.automatic_positions[1..]
    );
    assert_eq!(Document::parse(&bytes), Ok(after));
}

#[test]
fn position_updates_reclassify_and_clear_auto_points_without_touching_other_nodes() {
    let topology = [arrangement_workspace(99, &[1, 2, 3])];
    let initial = Document::default();
    let placed = fill_positions(&topology, &Positions::new());
    let (computed, _) = initial
        .apply_arrangement(&topology, placed.clone())
        .unwrap()
        .unwrap();
    let (edited, _) = computed
        .apply(
            patch(
                1,
                &[
                    move_node(id(1), -20.875, 40.125),
                    json!({"op":"clear_position","pane_id":id(2)}),
                ],
            ),
            &terminals(),
        )
        .unwrap();
    assert_eq!(edited.revision, 2);
    assert_eq!(edited.positions[0].pane_id, id(1));
    assert_eq!(edited.automatic_positions.len(), 1);
    assert_eq!(edited.automatic_positions[0].pane_id, id(3));
    assert_eq!(edited.automatic_positions[0].point(), placed[&id(3)]);
    assert_eq!(
        serde_json::to_value(edited.arrangement(&topology)).unwrap()["unplaced"],
        json!([id(2)])
    );
    let recomputed = fill_positions(&topology, &edited.arrangement_input(&topology).unwrap());
    let (after, _) = edited
        .apply_arrangement(&topology, recomputed)
        .unwrap()
        .unwrap();
    assert_eq!(after.positions, edited.positions);
    assert_eq!(after.automatic_positions[0].pane_id, id(2));
    let removed = [arrangement_workspace(99, &[3])];
    let before_pruning = serde_json::to_value(after.arrangement(&removed)).unwrap();
    assert_eq!(before_pruning["positions"].as_array().unwrap().len(), 1);
    assert_eq!(before_pruning["positions"][0]["pane_id"], json!(id(3)));
    let new = after.arrangement_input(&removed).unwrap();
    let (pruned, bytes) = after.apply_arrangement(&removed, new).unwrap().unwrap();
    assert_eq!(pruned.positions.len(), 0);
    assert_eq!(pruned.automatic_positions.len(), 1);
    assert_eq!(Document::parse(&bytes), Ok(pruned));
}

#[test]
fn arrangement_reports_only_finally_unplaced_current_ids_and_keeps_same_revision() {
    let topology = [
        arrangement_workspace(1, &[11, 12]),
        arrangement_workspace(2, &[21, 22]),
    ];
    let blockers = arrangement_points(&[
        (11, -1_000_000.0, -1_000_000.0),
        (12, 1_000_000.0, 1_000_000.0),
    ]);
    let (saved, _) = Document::default()
        .apply_arrangement(&topology, blockers.clone())
        .unwrap()
        .unwrap();
    let result = fill_positions(&topology, &saved.arrangement_input(&topology).unwrap());
    assert_eq!(result, blockers);
    assert_eq!(saved.apply_arrangement(&topology, result), Ok(None));
    assert_eq!(
        serde_json::to_value(saved.arrangement(&topology)).unwrap()["unplaced"],
        json!([id(21), id(22)])
    );
    let mut last = saved.clone();
    last.revision = MAX_REVISION;
    assert_eq!(last.apply_arrangement(&topology, blockers), Ok(None));
    assert_eq!(
        last.apply_arrangement(&topology, Positions::new()),
        Err(Error::Invalid)
    );
    assert_eq!(
        last.apply_arrangement(&[], Positions::new()),
        Err(Error::Limit)
    );
}

#[test]
fn arrangement_document_rejects_overlap_between_origins_and_enforces_total_limit() {
    let row = |pane| json!({"pane_id":id(pane),"x":40.0,"y":60.0});
    let parse = |manual: Vec<Value>, automatic: Vec<Value>| {
        Document::parse(
            &serde_json::to_vec(&json!({
                "schema_version":1,"revision":1,"paused":false,"links":[],
                "positions":manual,"automatic_positions":automatic,
            }))
            .unwrap(),
        )
    };
    assert_eq!(parse(vec![row(1)], vec![row(1)]), Err(Error::Invalid));
    assert_eq!(parse(vec![], vec![row(2), row(2)]), Err(Error::Invalid));
    assert_eq!(parse(vec![], vec![row(0)]), Err(Error::Invalid));
    let manual: Vec<_> = (1..=32).map(row).collect();
    let automatic: Vec<_> = (33..=64).rev().map(row).collect();
    let mixed = parse(manual.clone(), automatic.clone()).unwrap();
    assert_eq!(mixed.automatic_positions.first().unwrap().pane_id, id(33));
    let mut extra = automatic;
    extra.push(row(65));
    assert_eq!(parse(manual, extra), Err(Error::Limit));
}

fn movement_request(revision: u64, coordinates: &[(u128, f64, f64)]) -> MoveRequest {
    let moves: Vec<_> = coordinates
        .iter()
        .map(|&(pane, x, y)| json!({"pane_id":id(pane),"x":x,"y":y}))
        .collect();
    serde_json::from_value(json!({"base_revision":revision,"moves":moves})).unwrap()
}

fn initially_arranged() -> ([Top; 3], HashSet<Uuid>, Document) {
    let topology = [
        arrangement_workspace(11, &[1]),
        arrangement_workspace(12, &[2]),
        arrangement_workspace(13, &[3]),
    ];
    let (document, _) = Document::default()
        .apply_arrangement(&topology, fill_positions(&topology, &Positions::new()))
        .unwrap()
        .unwrap();
    (topology, terminals(), document)
}

#[test]
fn worktree_movement_requires_the_current_complete_group_and_preserves_relative_positions() {
    let key = "a".repeat(43);
    let topology = [
        Top::Worktree {
            key: key.clone(),
            members: vec![
                Member {
                    workspace_id: id(11),
                    panes: vec![id(1)],
                },
                Member {
                    workspace_id: id(12),
                    panes: vec![id(2)],
                },
            ],
        },
        arrangement_workspace(13, &[3]),
    ];
    let original = [(1, 40.125, 60.0), (2, 40.875, 260.0), (3, 540.0, 60.0)];
    let (before, _) = Document::default()
        .apply_arrangement(&topology, arrangement_points(&original))
        .unwrap()
        .unwrap();
    let (incomplete, _) = Document::default()
        .apply_arrangement(&topology, arrangement_points(&[original[0], original[2]]))
        .unwrap()
        .unwrap();
    let positions = [
        json!({"pane_id":id(1),"x":540.125,"y":60.0}),
        json!({"pane_id":id(2),"x":540.875,"y":260.0}),
    ];
    let nodes = terminals();
    let move_request = |document: &Document, key: &str, moves: &[Value]| {
        serde_json::from_value(json!({
            "base_revision":document.revision(),"worktree_key":key,"moves":moves,
        }))
        .unwrap()
    };
    let request = |document: &Document, key: &str, moves: &[Value]| {
        document.apply_moves(
            move_request(document, key, moves),
            &nodes,
            &nodes,
            &topology,
        )
    };
    for (document, requested_key, moves) in [
        (&before, "stale", positions.as_slice()),
        (&before, key.as_str(), &positions[..1]),
        (&incomplete, key.as_str(), positions.as_slice()),
    ] {
        assert_eq!(
            request(document, requested_key, moves),
            Err(Error::Conflict.into())
        );
    }
    let foreign = [
        positions[0].clone(),
        json!({"pane_id":id(3),"x":540.875,"y":260.0}),
    ];
    assert_eq!(
        request(&before, &key, &foreign),
        Err(Error::Conflict.into())
    );
    // A peer closed a member before sending a separate layout revision.
    let after_close = [
        arrangement_workspace(11, &[1]),
        arrangement_workspace(13, &[3]),
    ];
    let still_open = [id(1), id(3)].into();
    assert_eq!(
        before.apply_moves(
            move_request(&before, &key, &positions),
            &still_open,
            &still_open,
            &after_close,
        ),
        Err(Error::Conflict.into())
    );
    let (after, bytes) = request(&before, &key, &positions).unwrap();
    assert_eq!(after.revision(), before.revision() + 1);
    let corrected = after.arrangement_points(&topology);
    assert_ne!(
        corrected[&id(1)],
        Point {
            x: 540.125,
            y: 60.0
        }
    );
    assert_ne!(corrected[&id(1)], Point { x: 40.125, y: 60.0 });
    assert_eq!(corrected[&id(2)].x - corrected[&id(1)].x, 0.75);
    assert_eq!(corrected[&id(2)].y - corrected[&id(1)].y, 200.0);
    assert_eq!(corrected[&id(3)], Point { x: 540.0, y: 60.0 });
    assert_eq!(Document::parse(&bytes), Ok(after));
}

#[test]
fn corrected_movement_uses_automatic_positions_and_stores_only_the_selected_panes_as_manual() {
    let (topology, nodes, document) = initially_arranged();
    assert_eq!(
        document.arrangement_points(&topology),
        arrangement_points(&[(1, 40.0, 60.0), (2, 40.0, -100.0), (3, 40.0, 220.0)])
    );
    let (after, saved) = document
        .apply_moves(
            movement_request(1, &[(1, 40.0, -100.0)]),
            &nodes,
            &nodes,
            &topology,
        )
        .unwrap();
    assert_eq!(after.revision, 2);
    assert_eq!(after.positions.len(), 1);
    assert_eq!(after.positions[0].pane_id, id(1));
    assert_eq!(after.positions[0].point(), Point { x: 40.0, y: -260.0 });
    assert_eq!(after.automatic_positions, document.automatic_positions[1..]);
    assert_eq!(Document::parse(&saved), Ok(after));
}

#[test]
fn corrected_movement_keeps_fractional_spacing_and_preserves_nonoverlapping_requests() {
    let (topology, nodes, document) = initially_arranged();
    let (adjusted, _) = document
        .apply_moves(
            movement_request(1, &[(1, 40.125, 220.875), (2, 40.125, 60.875)]),
            &nodes,
            &nodes,
            &topology,
        )
        .unwrap();
    assert_eq!(
        adjusted.arrangement_points(&topology),
        arrangement_points(&[(1, 40.125, 540.875), (2, 40.125, 380.875), (3, 40.0, 220.0)])
    );
    let (untouched, _) = document
        .apply_moves(
            movement_request(1, &[(1, 640.125, 220.875), (2, 640.125, 60.875)]),
            &nodes,
            &nodes,
            &topology,
        )
        .unwrap();
    assert_eq!(
        untouched.arrangement_points(&topology),
        arrangement_points(&[
            (1, 640.125, 220.875),
            (2, 640.125, 60.875),
            (3, 40.0, 220.0)
        ])
    );
}

#[test]
fn direct_movement_rejects_the_whole_mixed_update_when_any_frame_pair_increases() {
    let (topology, nodes, document) = initially_arranged();
    let mixed = patch(
        1,
        &[
            add(id(1), id(2), trigger("manual movement", None)),
            move_node(id(1), 40.0, -100.0),
        ],
    );
    assert_eq!(
        document.apply_with_frame_guard(mixed, &nodes, &nodes, &topology),
        Err(MovementError::FrameOverlap)
    );
    assert!(document.links.is_empty() && document.positions.is_empty());
    assert_eq!(document.revision, 1);

    let (old_overlap, _) = Document::default()
        .apply(
            patch(
                0,
                &[
                    move_node(id(1), 0.0, 0.0),
                    move_node(id(2), 100.0, 0.0),
                    move_node(id(3), 500.0, 0.0),
                ],
            ),
            &nodes,
        )
        .unwrap();
    let previously_overlapping = old_overlap.arrangement_points(&topology);
    assert_eq!(
        old_overlap.apply_with_frame_guard(
            patch(1, &[move_node(id(2), 190.0, 0.0)]),
            &nodes,
            &nodes,
            &topology
        ),
        Err(MovementError::FrameOverlap),
        "reducing one pair cannot justify a new overlap in another"
    );
    let (shrunk, _) = old_overlap
        .apply_with_frame_guard(
            patch(1, &[move_node(id(2), 140.0, 0.0)]),
            &nodes,
            &nodes,
            &topology,
        )
        .unwrap();
    assert_ne!(shrunk.arrangement_points(&topology), previously_overlapping);
    let (line_only, _) = old_overlap
        .apply_with_frame_guard(
            patch(1, &[add(id(1), id(2), trigger("line only", None))]),
            &nodes,
            &nodes,
            &topology,
        )
        .unwrap();
    assert_eq!(
        line_only.arrangement_points(&topology),
        previously_overlapping
    );
}

#[test]
fn movement_rejects_invalid_targets_and_cannot_commit_for_an_old_revision() {
    let (topology, nodes, document) = initially_arranged();
    for (revision, coordinates, expected) in [
        (0, vec![(1, 300.5, 1.0)], Error::Conflict),
        (1, vec![], Error::Limit),
        (1, vec![(1, 300.5, 1.0), (99, 0.0, 0.0)], Error::Invalid),
        (1, vec![(1, 300.5, 1.0), (1, 310.5, 1.0)], Error::Invalid),
        (
            1,
            (0..=(MAX_OPERATIONS as u128))
                .map(|pane| (pane + 1, 20.0, 20.0))
                .collect(),
            Error::Limit,
        ),
    ] {
        assert_eq!(
            document.apply_moves(
                movement_request(revision, &coordinates),
                &nodes,
                &nodes,
                &topology
            ),
            Err(expected.into())
        );
    }
    for value in [
        json!({"base_revision":1,"moves":[{"pane_id":id(1),"x":1_000_000.5,"y":60.0}]}),
        json!({"base_revision":1,"moves":[{"pane_id":id(1),"x":40.0,"y":null}]}),
        json!({"base_revision":1,"moves":[{"pane_id":id(1),"x":40.0,"y":60.0,"kind":"move"}]}),
        json!({"base_revision":1,"moves":[{"pane_id":id(1),"x":40.0,"y":60.0}],"force":true}),
    ] {
        assert!(serde_json::from_value::<MoveRequest>(value).is_err());
    }
    assert!(document.positions.is_empty());
    assert_eq!(document.revision, 1);
}

#[test]
fn corrected_movement_reports_the_missing_legal_placement_without_writing() {
    let topology = [
        arrangement_workspace(11, &[1, 2]),
        arrangement_workspace(12, &[3]),
    ];
    let nodes = terminals();
    let (document, _) = Document::default()
        .apply_arrangement(
            &topology,
            arrangement_points(&[
                (1, -1_000_000.0, -1_000_000.0),
                (2, 1_000_000.0, 1_000_000.0),
            ]),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        document.apply_moves(
            movement_request(1, &[(3, 0.0, 0.0)]),
            &nodes,
            &nodes,
            &topology
        ),
        Err(MovementError::FrameOverlap)
    );
    assert_eq!(document.revision, 1);
    assert!(document.positions.is_empty());
}

#[test]
fn corrected_movement_uses_the_first_existing_point_in_request_order() {
    let topology = [
        arrangement_workspace(11, &[1]),
        arrangement_workspace(12, &[2]),
        arrangement_workspace(13, &[3]),
        arrangement_workspace(14, &[4]),
    ];
    let nodes = (1..=4).map(id).collect();
    let original = arrangement_points(&[
        (1, 40.0, -260.0),
        (2, 40.0, -20.0),
        (3, 380.0, -400.0),
        (4, 380.0, 20.0),
    ]);
    let (document, _) = Document::default()
        .apply_arrangement(&topology, original)
        .unwrap()
        .unwrap();
    let (after, _) = document
        .apply_moves(
            movement_request(1, &[(2, 80.0, 40.0), (1, 160.0, 380.0)]),
            &nodes,
            &nodes,
            &topology,
        )
        .unwrap();
    assert_eq!(
        after.arrangement_points(&topology),
        arrangement_points(&[
            (1, 120.0, 380.0),
            (2, 40.0, 40.0),
            (3, 380.0, -400.0),
            (4, 380.0, 20.0),
        ])
    );
}

#[test]
fn corrected_movement_finishes_initial_arrangement_in_the_same_revision() {
    let topology = [arrangement_workspace(11, &[1, 2])];
    let nodes = [id(1), id(2)].into_iter().collect();
    let (after, bytes) = Document::default()
        .apply_moves(
            movement_request(0, &[(1, 1_000_000.0, 1_000_000.0)]),
            &nodes,
            &nodes,
            &topology,
        )
        .unwrap();
    let reopened = Document::parse(&bytes).unwrap();
    let points = reopened.arrangement_points(&topology);
    assert_eq!(after, reopened);
    assert_eq!(after.revision, 1);
    assert_eq!(
        points,
        arrangement_points(&[(1, 1_000_000.0, 1_000_000.0), (2, 280.0, 60.0)])
    );
    assert_eq!(after.positions.len(), 1);
    assert_eq!(reopened.arrangement_input(&topology), None);
}

#[test]
fn corrected_movement_fills_space_opened_by_the_move_in_the_same_revision() {
    let topology = [
        arrangement_workspace(11, &[1, 2]),
        arrangement_workspace(12, &[3, 4]),
    ];
    let nodes = (1..=4).map(id).collect();
    let blocked = arrangement_points(&[
        (1, -1_000_000.0, -1_000_000.0),
        (2, 1_000_000.0, 1_000_000.0),
    ]);
    assert_eq!(fill_positions(&topology, &blocked), blocked);
    let (document, _) = Document::default()
        .apply_arrangement(&topology, blocked)
        .unwrap()
        .unwrap();
    let (after, bytes) = document
        .apply_moves(
            movement_request(1, &[(2, -999_640.0, -999_960.0)]),
            &nodes,
            &nodes,
            &topology,
        )
        .unwrap();
    let reopened = Document::parse(&bytes).unwrap();
    let points = reopened.arrangement_points(&topology);
    assert_eq!(reopened.revision, 2);
    assert_eq!(reopened, after);
    assert_eq!(reopened.arrangement_input(&topology), None);
    assert_eq!(
        points[&id(2)],
        Point {
            x: -999_640.0,
            y: -999_960.0,
        }
    );
    assert_eq!(
        points[&id(1)],
        Point {
            x: -1_000_000.0,
            y: -1_000_000.0
        }
    );
    assert_eq!(reopened.positions.len(), 1);
    assert_eq!(points.len(), 4);
}

#[test]
fn public_link_reports_usage_and_both_pause_causes_without_reservation_data() {
    let terms = terminals();
    let (mut doc, _) = Document::default()
        .apply(patch(0, &[add(id(1), id(2), trigger("run", None))]), &terms)
        .unwrap();
    let public =
        |doc: &Document| serde_json::to_value(doc.view(&terms)).unwrap()["links"][0].clone();
    let initial = public(&doc);
    assert_eq!(
        (
            initial["used"].as_u64(),
            initial["user_paused"].as_bool(),
            initial["limit_reached"].as_bool(),
            initial["paused"].as_bool()
        ),
        (Some(0), Some(false), Some(false), Some(false))
    );
    doc.links[0].limit = 1;
    doc.links[0].usage.used = 2;
    doc.links[0].usage.last_slot = Some(id(42));
    doc.links[0].usage.epoch = 9;
    doc.links[0].paused = true;
    let link = public(&doc);
    assert_eq!(
        (
            link["used"].as_u64(),
            link["user_paused"].as_bool(),
            link["limit_reached"].as_bool(),
            link["paused"].as_bool()
        ),
        (Some(2), Some(true), Some(true), Some(true))
    );
    assert!(
        link.get("usage").is_none()
            && link.get("last_slot").is_none()
            && link.get("epoch").is_none()
    );
}

#[test]
fn remote_registration_survives_offline_and_rekey_is_atomic() {
    let terms = terminals();
    let key = Endpoint::Remote {
        machine_id: id(50),
        pane_id: id(51),
    };
    let next_key = Endpoint::Remote {
        machine_id: id(50),
        pane_id: id(52),
    };
    let live: HashSet<_> = [key, next_key].into();
    let operations = [
        json!({"op":"add_node","key":key,"x":12,"y":13}),
        json!({"op":"add","from":id(1),"to":key,"rule":trigger("go",None),"limit":10}),
    ];
    let (doc, bytes) = Document::default()
        .apply_for_graph(patch(0, &operations), &terms, &terms, &live)
        .unwrap();
    assert_eq!(Document::parse(&bytes), Ok(doc.clone()));
    let (offline, _) = doc
        .apply_for_graph(
            patch(1, &[json!({"op":"pause_all","paused":true})]),
            &terms,
            &terms,
            &HashSet::new(),
        )
        .unwrap();
    assert_eq!(offline.remote_nodes().len(), 1);
    assert_eq!(offline.settings_view(&terms).link_ids().count(), 1);
    assert_eq!(
        offline
            .view_for_endpoints(&terms.iter().copied().map(Endpoint::Local).collect())
            .link_ids()
            .count(),
        0
    );
    assert!(
        offline
            .apply_for_graph(
                patch(
                    2,
                    &[json!({"op":"rekey_node","key":key,"new_key":next_key})]
                ),
                &terms,
                &terms,
                &HashSet::new()
            )
            .is_err()
    );
    let (rekeyed, _) = offline
        .apply_for_graph(
            patch(
                2,
                &[json!({"op":"rekey_node","key":key,"new_key":next_key})],
            ),
            &terms,
            &terms,
            &live,
        )
        .unwrap();
    assert_eq!(rekeyed.remote_nodes()[0].key, next_key);
    assert_eq!(rekeyed.links[0].to, next_key);
    assert_eq!(offline.remote_nodes()[0].key, key);
}

#[test]
fn remote_registration_is_bounded_and_delegate_is_supported() {
    let terms = terminals();
    let nodes: Vec<_> = (1..=65)
        .map(|n| Endpoint::Remote {
            machine_id: id(80),
            pane_id: id(100 + n),
        })
        .collect();
    let live: HashSet<_> = nodes.iter().copied().collect();
    let mut doc = Document::default();
    for key in nodes.iter().take(64) {
        let op = json!({"op":"add_node","key":key,"x":0,"y":0});
        doc = doc
            .apply_for_graph(patch(doc.revision(), &[op]), &terms, &terms, &live)
            .unwrap()
            .0;
    }
    assert_eq!(
        doc.apply_for_graph(
            patch(
                doc.revision(),
                &[json!({"op":"add_node","key":nodes[64],"x":0,"y":0})]
            ),
            &terms,
            &terms,
            &live
        ),
        Err(Error::Limit)
    );
    let op = json!({"op":"add","from":id(1),"to":nodes[0],"rule":{"kind":"approval","mode":"delegate","output_lines":2},"limit":10});
    let (doc, bytes) = doc
        .apply_for_graph(patch(doc.revision(), &[op]), &terms, &terms, &live)
        .unwrap();
    assert_eq!(Document::parse(&bytes), Ok(doc));
}

#[test]
fn remote_rekey_rejects_another_machine_or_registered_target_without_mutation() {
    let terms = terminals();
    let a = Endpoint::Remote {
        machine_id: id(71),
        pane_id: id(72),
    };
    let b = Endpoint::Remote {
        machine_id: id(71),
        pane_id: id(73),
    };
    let other = Endpoint::Remote {
        machine_id: id(74),
        pane_id: id(73),
    };
    let live = [a, b, other].into();
    let (doc, bytes) = Document::default()
        .apply_for_graph(
            patch(
                0,
                &[
                    json!({"op":"add_node","key":a,"x":1,"y":2}),
                    json!({"op":"add_node","key":b,"x":3,"y":4}),
                    json!({"op":"add","from":id(1),"to":a,"rule":trigger("go",None),"limit":2}),
                ],
            ),
            &terms,
            &terms,
            &live,
        )
        .unwrap();
    for target in [b, other] {
        assert!(
            doc.apply_for_graph(
                patch(1, &[json!({"op":"rekey_node","key":a,"new_key":target})]),
                &terms,
                &terms,
                &live
            )
            .is_err()
        );
        assert_eq!(doc.encode().unwrap(), bytes);
    }
    let (removed, _) = doc
        .apply_for_graph(
            patch(1, &[json!({"op":"remove_node","key":a})]),
            &terms,
            &terms,
            &HashSet::new(),
        )
        .unwrap();
    assert_eq!(removed.remote_nodes().len(), 1);
    assert_eq!(removed.settings_view(&terms).link_ids().count(), 0);
}

#[test]
fn remote_frame_guard_checks_retained_machines_and_namespaces_panes() {
    let terms = terminals();
    let topology = [Top::Workspace(Member {
        workspace_id: id(10),
        panes: vec![id(1)],
    })];
    let first = Endpoint::Remote {
        machine_id: id(80),
        pane_id: id(99),
    };
    let second = Endpoint::Remote {
        machine_id: id(81),
        pane_id: id(99),
    };
    let live = [first, second].into();
    let (doc, _) = Document::default()
        .apply_for_graph_with_frame_guard(
            patch(
                0,
                &[
                    move_node(id(1), 0.0, 0.0),
                    json!({"op":"add_node","key":first,"x":1000,"y":0}),
                    json!({"op":"add_node","key":second,"x":2000,"y":0}),
                ],
            ),
            &terms,
            &terms,
            &live,
            &topology,
        )
        .unwrap();
    for (key, x) in [(first, 0), (second, 1000)] {
        assert_eq!(
            doc.apply_for_graph_with_frame_guard(
                patch(
                    1,
                    &[json!({"op":"move_remote_node","key":key,"x":x,"y":0}),]
                ),
                &terms,
                &terms,
                &HashSet::new(),
                &topology
            ),
            Err(MovementError::FrameOverlap)
        );
    }
    let (moved, _) = doc
        .apply_for_graph_with_frame_guard(
            patch(
                1,
                &[json!({"op":"move_remote_node","key":first,"x":1500,"y":0})],
            ),
            &terms,
            &terms,
            &HashSet::new(),
            &topology,
        )
        .unwrap();
    assert_eq!(moved.remote_nodes().len(), 2);
    assert_eq!(doc.revision(), 1);
}

#[test]
fn topology_is_required_for_remote_node_edits_and_local_moves() {
    let key = Endpoint::Remote {
        machine_id: id(50),
        pane_id: id(51),
    };
    let replacement = Endpoint::Remote {
        machine_id: id(50),
        pane_id: id(52),
    };
    for operation in [
        move_node(id(1), 1.0, 2.0),
        json!({"op":"add_node","key":key,"x":1,"y":2}),
        json!({"op":"move_remote_node","key":key,"x":1,"y":2}),
        json!({"op":"rekey_node","key":key,"new_key":replacement}),
        json!({"op":"remove_node","key":key}),
    ] {
        assert!(patch(0, &[operation]).moves_nodes());
    }
    assert!(!patch(0, &[json!({"op":"pause_all","paused":true})]).moves_nodes());
}

#[test]
fn catalog_requirements_cover_each_add_and_rekey_without_blocking_offline_edits() {
    let a = Endpoint::Remote {
        machine_id: id(70),
        pane_id: id(71),
    };
    let b = Endpoint::Remote {
        machine_id: id(70),
        pane_id: id(72),
    };
    let changed = patch(
        0,
        &[
            json!({"op":"add_node","key":a,"x":1,"y":2}),
            json!({"op":"rekey_node","key":a,"new_key":b}),
            json!({"op":"move_remote_node","key":b,"x":3,"y":4}),
            json!({"op":"remove_node","key":b}),
        ],
    );
    assert_eq!(changed.catalog_requirements(), HashSet::from([a, b]));
    let terms = terminals();
    assert_eq!(
        Document::default().apply_for_graph(changed, &terms, &terms, &HashSet::from([b])),
        Err(Error::Invalid)
    );
    let operations = [
        json!({"op":"add_node","key":a,"x":1,"y":2}),
        json!({"op":"rekey_node","key":a,"new_key":b}),
        json!({"op":"remove_node","key":b}),
    ];
    let (result, _) = Document::default()
        .apply_for_graph(
            patch(0, &operations),
            &terms,
            &terms,
            &HashSet::from([a, b]),
        )
        .unwrap();
    assert!(result.remote_nodes().is_empty());
    let no_new_target = patch(
        0,
        &[
            json!({"op":"move_remote_node","key":a,"x":1,"y":2}),
            json!({"op":"remove_node","key":a}),
            move_node(id(1), 0.0, 0.0),
            json!({"op":"pause_all","paused":true}),
        ],
    );
    assert!(no_new_target.catalog_requirements().is_empty());
    let same = patch(
        0,
        &[
            json!({"op":"add_node","key":a,"x":1,"y":2}),
            json!({"op":"add_node","key":a,"x":3,"y":4}),
        ],
    );
    assert_eq!(same.catalog_requirements(), HashSet::from([a]));
    // Extraction is not validation; the actual update still rejects duplicate nodes.
    assert_eq!(
        Document::default().apply_for_graph(same, &terms, &terms, &HashSet::from([a])),
        Err(Error::Invalid)
    );
}

#[test]
fn remote_pair_triggers_roundtrip_and_reject_invalid_endpoints_and_rules() {
    let terms = terminals();
    let a = Endpoint::Remote {
        machine_id: id(71),
        pane_id: id(72),
    };
    let same_machine = Endpoint::Remote {
        machine_id: id(71),
        pane_id: id(73),
    };
    // The same pane UUID on another machine denotes a different endpoint.
    let other_machine = Endpoint::Remote {
        machine_id: id(74),
        pane_id: id(72),
    };
    let unregistered = Endpoint::Remote {
        machine_id: id(74),
        pane_id: id(75),
    };
    let live = HashSet::from([a, same_machine, other_machine, unregistered]);
    let nodes =
        [a, same_machine, other_machine].map(|key| json!({"op":"add_node","key":key,"x":1,"y":2}));
    let (doc, bytes) = Document::default()
        .apply_for_graph(patch(0, &nodes), &terms, &terms, &live)
        .unwrap();
    for to in [same_machine, other_machine] {
        for on in ["done", "blocked"] {
            let mut rule = trigger("go", None);
            rule["on"] = json!(on);
            let op = json!({"op":"add","from":a,"to":to,"rule":rule,"limit":10});
            let (valid, encoded) = doc
                .apply_for_graph(patch(doc.revision(), &[op.clone()]), &terms, &terms, &live)
                .unwrap();
            assert_eq!(Document::parse(&encoded), Ok(valid.clone()));
            assert_eq!(
                valid.apply_for_graph(patch(valid.revision(), &[op]), &terms, &terms, &live),
                Err(Error::Invalid)
            );
        }
    }
    for (from, to, rule) in [
        (a, a, trigger("go", None)),
        (a, unregistered, trigger("go", None)),
    ] {
        let op = json!({"op":"add","from":from,"to":to,"rule":rule,"limit":10});
        assert_eq!(
            doc.apply_for_graph(
                patch(
                    doc.revision(),
                    &[json!({"op":"pause_all","paused":true}), op,]
                ),
                &terms,
                &terms,
                &live
            ),
            Err(Error::Invalid)
        );
        assert_eq!(doc.encode().unwrap(), bytes);
    }
    let (valid, encoded) = doc.apply_for_graph(patch(doc.revision(), &[
        json!({"op":"add","from":a,"to":other_machine,"rule":trigger("go",None),"limit":10}),
    ]), &terms, &terms, &live).unwrap();
    assert_eq!(Document::parse(&encoded), Ok(valid));
}

#[test]
fn remote_supervision_preserves_full_endpoint_identity_and_offline_configuration() {
    let terms = terminals();
    let a = Endpoint::Remote {
        machine_id: id(71),
        pane_id: id(72),
    };
    let same = Endpoint::Remote {
        machine_id: id(71),
        pane_id: id(73),
    };
    let other = Endpoint::Remote {
        machine_id: id(74),
        pane_id: id(72),
    };
    let live = HashSet::from([a, same, other]);
    let ops = [a, same, other].map(|key| json!({"op":"add_node","key":key,"x":0,"y":0}));
    let (doc, _) = Document::default()
        .apply_for_graph(patch(0, &ops), &terms, &terms, &live)
        .unwrap();
    let operations = [
        json!({"op":"add","from":id(1),"to":a,"rule":{"kind":"supervise"},"limit":10}),
        json!({"op":"add","from":same,"to":a,"rule":{"kind":"supervise"},"limit":10}),
        json!({"op":"add","from":other,"to":a,"rule":{"kind":"supervise"},"limit":10}),
    ];
    let (doc, bytes) = doc
        .apply_for_graph(patch(doc.revision(), &operations), &terms, &terms, &live)
        .unwrap();
    let reopened = Document::parse(&bytes).unwrap();
    let groups = reopened.settings_view(&terms).supervision_groups();
    assert_eq!(
        groups[&a].members().keys().copied().collect::<Vec<_>>(),
        vec![Endpoint::Local(id(1)), same, other]
    );
    let duplicate =
        json!({"op":"add","from":same,"to":other,"rule":{"kind":"supervise"},"limit":10});
    assert_eq!(
        doc.apply_for_graph(patch(doc.revision(), &[duplicate]), &terms, &terms, &live),
        Err(Error::Invalid)
    );
    let approval = json!({"op":"add","from":same,"to":a,"rule":{"kind":"approval","mode":"delegate","output_lines":2},"limit":10});
    let (with_approval, encoded) = doc
        .apply_for_graph(patch(doc.revision(), &[approval]), &terms, &terms, &live)
        .unwrap();
    assert_eq!(Document::parse(&encoded), Ok(with_approval));
}

#[test]
fn remote_approval_notify_and_delegate_roundtrip_at_all_entries() {
    let terms = terminals();
    let remote_a = Endpoint::Remote {
        machine_id: id(71),
        pane_id: id(72),
    };
    let same = Endpoint::Remote {
        machine_id: id(71),
        pane_id: id(73),
    };
    let other = Endpoint::Remote {
        machine_id: id(74),
        pane_id: id(72),
    };
    let replacement = Endpoint::Remote {
        machine_id: id(71),
        pane_id: id(75),
    };
    let live = HashSet::from([remote_a, same, other, replacement]);
    let ops = [remote_a, same, other].map(|key| json!({"op":"add_node","key":key,"x":0,"y":0}));
    let (nodes, _) = Document::default()
        .apply_for_graph(patch(0, &ops), &terms, &terms, &live)
        .unwrap();
    let delegate = json!({"kind":"approval","mode":"delegate","output_lines":2});
    for (from, to) in [
        (Endpoint::Local(id(1)), remote_a),
        (remote_a, Endpoint::Local(id(1))),
        (remote_a, same),
        (remote_a, other),
    ] {
        let add = |rule| json!({"op":"add","from":from,"to":to,"rule":rule,"limit":10});
        let (doc, bytes) = nodes
            .apply_for_graph(
                patch(nodes.revision(), &[add(approval(2))]),
                &terms,
                &terms,
                &live,
            )
            .unwrap();
        assert_eq!(Document::parse(&bytes), Ok(doc.clone()));
        let view = doc.settings_view(&terms);
        let link = view.triggers().next().unwrap();
        assert_eq!(
            link.delivery_kind(),
            Some(trigger::DeliveryKind::ApprovalNotice)
        );
        let text = link.delivery_text("", &["approval?"], 16384).unwrap();
        assert!(text.contains("返答は利用者が行います"));
        assert!(!text.contains("reply-approval"));
        if let Endpoint::Remote { pane_id, .. } = from {
            assert!(text.contains(&format!("pane {}", &pane_id.to_string()[..8])));
            assert!(text.contains(&from.to_string()));
        }
        let (direct, direct_bytes) = nodes
            .apply_for_graph(
                patch(nodes.revision(), &[add(delegate.clone())]),
                &terms,
                &terms,
                &live,
            )
            .unwrap();
        assert_eq!(Document::parse(&direct_bytes), Ok(direct.clone()));
        assert_eq!(
            direct
                .settings_view(&terms)
                .triggers()
                .next()
                .unwrap()
                .delivery_kind(),
            Some(trigger::DeliveryKind::ApprovalDelegation)
        );
        let id = link.identity().id;
        let edit = json!({"op":"edit","id":id,"rule":delegate,"limit":10});
        let (edited, edited_bytes) = doc
            .apply_for_graph(patch(doc.revision(), &[edit]), &terms, &terms, &live)
            .unwrap();
        assert_eq!(Document::parse(&edited_bytes), Ok(edited.clone()));
        assert_eq!(
            edited
                .settings_view(&terms)
                .triggers()
                .next()
                .unwrap()
                .delivery_kind(),
            Some(trigger::DeliveryKind::ApprovalDelegation)
        );
        let mut raw: Value = serde_json::from_slice(&bytes).unwrap();
        raw["links"][0]["rule"]["mode"] = json!("delegate");
        let parsed = Document::parse(&serde_json::to_vec(&raw).unwrap()).unwrap();
        assert_eq!(
            parsed
                .settings_view(&terms)
                .triggers()
                .next()
                .unwrap()
                .delivery_kind(),
            Some(trigger::DeliveryKind::ApprovalDelegation)
        );
        assert_eq!(
            doc.apply_for_graph(
                patch(doc.revision(), &[add(approval(2))]),
                &terms,
                &terms,
                &live
            ),
            Err(Error::Invalid)
        );
    }
    let (doc, _) = nodes
        .apply_for_graph(
            patch(
                nodes.revision(),
                &[json!({"op":"add","from":remote_a,"to":same,"rule":{"kind":"approval","mode":"delegate","output_lines":2},"limit":10})],
            ),
            &terms,
            &terms,
            &live,
        )
        .unwrap();
    let (rekeyed, bytes) = doc
        .apply_for_graph(
            patch(
                doc.revision(),
                &[json!({"op":"rekey_node","key":remote_a,"new_key":replacement})],
            ),
            &terms,
            &terms,
            &live,
        )
        .unwrap();
    assert_eq!(Document::parse(&bytes), Ok(rekeyed.clone()));
    assert_eq!(
        rekeyed
            .settings_view(&terms)
            .triggers()
            .next()
            .unwrap()
            .delivery_kind(),
        Some(trigger::DeliveryKind::ApprovalDelegation)
    );
    assert_eq!(
        nodes.apply_for_graph(
            patch(
                nodes.revision(),
                &[json!({"op":"add","from":remote_a,"to":remote_a,"rule":approval(2),"limit":10})]
            ),
            &terms,
            &terms,
            &live
        ),
        Err(Error::Invalid)
    );
}
