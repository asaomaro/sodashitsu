use sodashitsu_terminal::{
    Appearance, Config, Error, Limits, QueryContext, ResponseRole, Session, WidthProfile,
};

fn config(width: WidthProfile) -> Config {
    Config {
        cols: 12,
        rows: 3,
        scrollback: 8,
        width,
        ..Config::default()
    }
}

#[test]
fn constructors_keep_owner_default_independent_of_width() {
    for width in [WidthProfile::Mirror6, WidthProfile::Replica11] {
        for mut s in [
            Session::new(config(width)).unwrap(),
            Session::new_with_context(config(width), QueryContext::default()).unwrap(),
            Session::new_with_role(config(width), ResponseRole::Owner).unwrap(),
        ] {
            assert_eq!(s.response_role(), ResponseRole::Owner);
            s.write("\x1b[5n").unwrap();
            assert_eq!(s.take_responses(), ["\x1b[0n"]);
        }
    }
}

#[test]
fn replicas_suppress_all_query_families_without_response_poison() {
    let queries = "\x1b[c\x1b[>c\x1b[5n\x1b[6n\x1b[?6n\x1b[4$p\x1b[?7$p\x1b[14t\x1b[16t\x1b]4;1;?\x07\x1b]10;?\x07\x1b]11;?\x07\x1b]12;?\x07\x1bP$qm\x1b\\\x1b[?996n";
    for width in [WidthProfile::Mirror6, WidthProfile::Replica11] {
        let mut owner = Session::new(config(width)).unwrap();
        owner.write(queries).unwrap();
        assert_eq!(owner.take_responses().len(), 15);
        let mut replica = Session::new_with_role(config(width), ResponseRole::Replica).unwrap();
        replica.write(&queries.repeat(3000)).unwrap();
        assert!(!replica.is_poisoned());
        assert!(replica.take_responses().is_empty());
        replica.write("after").unwrap();
        assert_eq!(replica.view().active().cursor(), (5, 0));
        let mut owner = Session::new(config(width)).unwrap();
        assert_eq!(owner.write(&queries.repeat(3000)), Err(Error::Poisoned));
    }
}

#[test]
fn role_survives_partial_parser_checkpoint_context_notify_resize_and_reset() {
    for width in [WidthProfile::Mirror6, WidthProfile::Replica11] {
        let mut s = Session::new_with_role(config(width), ResponseRole::Replica).unwrap();
        s.write("\x1b]2;title\x07\x1b]9;4;1;50\x07\x1b[?2031;1049h\x1b]10;")
            .unwrap();
        let mut restored = Session::restore(&s.checkpoint().unwrap()).unwrap();
        for term in [&mut s, &mut restored] {
            assert_eq!(term.response_role(), ResponseRole::Replica);
            term.update_context(QueryContext {
                appearance: Appearance::Light,
                ..QueryContext::default()
            })
            .unwrap();
            let count = term.operation_count();
            term.notify_appearance_may_have_changed().unwrap();
            assert_eq!(term.operation_count(), count);
            term.write("?\x07\x1b[6n").unwrap();
            term.resize(14, 4).unwrap();
            assert!(term.take_responses().is_empty());
            assert!(term.view().alternate_active());
            assert_eq!(term.metadata().title(), "title");
            assert_eq!(term.metadata().progress(), Some("4;1;50"));
        }
        assert_eq!(
            s.view().projection().unwrap(),
            restored.view().projection().unwrap()
        );
        restored.reset();
        assert_eq!(restored.response_role(), ResponseRole::Replica);
        assert_eq!(restored.dimensions(), (12, 3));
        assert_eq!(restored.metadata().title(), "");
        restored.write("\x1b[c\x1b[?2031h").unwrap();
        restored
            .update_context(QueryContext {
                appearance: Appearance::Light,
                ..QueryContext::default()
            })
            .unwrap();
        restored.notify_appearance_may_have_changed().unwrap();
        assert!(restored.take_responses().is_empty());
    }
}

#[test]
fn replica_still_enforces_finite_admission_budgets() {
    let mut s = Session::new_with_role(
        Config {
            limits: Limits {
                input_bytes: 6,
                operations: 2,
                allocated_cells: 200,
            },
            ..config(WidthProfile::Replica11)
        },
        ResponseRole::Replica,
    )
    .unwrap();
    s.write("ab").unwrap();
    assert_eq!(s.write("12345"), Err(Error::InputBudget));
    assert_eq!(s.resize(40, 3), Err(Error::CellBudget));
    assert_eq!(s.accepted_input_bytes(), 2);
    s.write("cd").unwrap();
    assert_eq!(s.resize(11, 3), Err(Error::OperationBudget));
    assert_eq!(s.dimensions(), (12, 3));
    assert!(!s.is_poisoned());
}
