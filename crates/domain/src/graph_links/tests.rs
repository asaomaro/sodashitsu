use super::*;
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

fn patch(revision: u64, operations: &[Value]) -> Patch {
    serde_json::from_value(json!({"base_revision":revision,"operations":operations})).unwrap()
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
    assert_eq!((next.links[0].from, next.links[0].to), (id(1), id(2)));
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
        add(id(1), Uuid::nil(), approval(1)),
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
    assert_eq!(replacement.links[0].to, id(3));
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
        original.apply(patch(0, &vec![pause.clone(); 65]), &terminals()),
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
            from: id(1000 + n),
            to: id(1),
            rule: rule.clone(),
            limit: 1,
            paused: false,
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
