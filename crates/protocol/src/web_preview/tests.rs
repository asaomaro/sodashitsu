use super::*;

#[test]
fn preview_registration_matches_the_fixed_name_and_port_boundaries() {
    assert_eq!(Name::parse("\u{feff} Web \u{feff}"), Name::parse("Web"));
    let next_line = "\u{0085}Web\u{0085}";
    assert_eq!(Name::parse(next_line).unwrap().as_str(), next_line);
    assert!(Name::parse("\u{0085}").is_some());
    for (name, present) in [
        ("  ".into(), false),
        ("界".repeat(80), true),
        ("界".repeat(81), false),
        ("😀".repeat(40), true),
        (format!("{}A", "😀".repeat(40)), false),
    ] {
        assert_eq!(
            Command::parse(Method::Register, json!({"name":name,"port":1})).is_ok(),
            present
        );
    }
    for (port, present) in [(0, false), (1, true), (65535, true), (65536, false)] {
        let result = Command::parse(Method::Register, json!({"name":"  Web  ","port":port}));
        assert_eq!(result.is_ok(), present);
        if let Ok(Command::Register(register)) = result {
            assert_eq!(register.name.as_str(), "Web");
            assert_eq!(u32::from(register.port.get()), port);
            assert!(!register.replace);
        }
    }
    for params in [
        json!({"name":"web","port":1,"replace":null}),
        json!({"name":"web","port":1,"host":"example.invalid"}),
        json!({"name":"web","port":1,"url":"https://example.invalid"}),
        json!({"name":"web","port":1,"command":"fixture"}),
        json!({"name":"web","port":"1"}),
        json!({"name":"web","port":1.5}),
    ] {
        assert!(Command::parse(Method::Register, params).is_err());
    }
}

#[test]
fn preview_scope_and_mutation_use_exact_targets_and_generation() {
    let original = json!({
        "workspace_id":Uuid::from_u128(1),"pane_id":Uuid::from_u128(2),
        "run_id":Uuid::from_u128(3),"id":Uuid::from_u128(4),
        "expected_generation":Uuid::from_u128(5),
    });
    let (target, command) = Command::scoped(Method::Stop, original.clone()).unwrap();
    assert_eq!(target.run_id, Uuid::from_u128(3));
    assert!(
        matches!(command, Command::Stop(item) if item.id == Uuid::from_u128(4)
        && item.expected_generation == Uuid::from_u128(5))
    );
    for field in [
        "workspace_id",
        "pane_id",
        "run_id",
        "id",
        "expected_generation",
    ] {
        let mut input = original.clone();
        input[field] = json!(Uuid::nil());
        assert!(Command::scoped(Method::Stop, input).is_err());
        let mut input = original.clone();
        input.as_object_mut().unwrap().remove(field);
        assert!(Command::scoped(Method::Remove, input).is_err());
    }
    assert!(Command::parse(Method::List, json!({"pane_id":Uuid::from_u128(2)})).is_err());
    assert!(Command::parse(Method::Stop, original).is_err());
}

#[test]
fn maximum_wire_app_list_fits_including_the_envelope_and_newline() {
    let sample_id = Uuid::from_u128(1);
    let name = Name::parse(&"\u{0001}".repeat(80)).unwrap();
    let apps = vec![
        App {
            id: sample_id,
            generation: sample_id,
            target: Target {
                workspace_id: sample_id,
                pane_id: sample_id,
                run_id: sample_id,
            },
            name,
            port: NonZeroU16::MAX,
            state: State::Registered,
        };
        PANE_APPS
    ];
    assert_eq!(serde_json::to_string(&apps[0]).unwrap().len(), 772);
    let response = serde_json::to_string(&Reply::List(apps).value()).unwrap();
    assert!(response.len() + 1024 + 1 <= PANE_REPLY_BYTES);
}

#[test]
fn pane_preview_open_is_a_closed_request_in_the_current_run() {
    use crate::pane_invocation::{Capability, Operation, Request as Invocation};
    let target = PaneTarget {
        pane_id: Uuid::from_u128(1),
        run_id: Uuid::from_u128(2),
    };
    let mut request = Invocation::status(target, Capability::new([3; 32]));
    let app = Selection {
        id: Uuid::from_u128(4),
        expected_generation: Uuid::from_u128(5),
    };
    let viewer_id = Uuid::from_u128(6);
    for offered in [None, Some(viewer_id)] {
        let expected = pane_open::Request {
            app,
            viewer_id: offered,
        };
        request.operation = Operation::PreviewOpen(expected);
        let encoded = request.encode();
        let parsed = Invocation::parse(&encoded).unwrap();
        assert_eq!(parsed.target, target);
        assert_eq!(parsed.capability.bytes(), &[3; 32]);
        assert!(matches!(parsed.operation, Operation::PreviewOpen(actual) if actual == expected));
        assert!(encoded.len() <= crate::pane_invocation::LINE_BYTES);
    }
    let request = pane_open::Request {
        app,
        viewer_id: Some(viewer_id),
    };
    let mut missing_generation = request.params();
    missing_generation
        .as_object_mut()
        .unwrap()
        .remove("expected_generation");
    assert!(pane_open::Request::parse(missing_generation).is_err());
    for (field, value) in [
        ("id", json!("0000")),
        ("expected_generation", json!(Uuid::nil())),
        ("viewer_id", Value::Null),
        ("pane_id", json!(target.pane_id)),
        ("port", json!(5173)),
        ("url", json!("http://localhost:5173")),
    ] {
        let mut invalid = request.params();
        invalid[field] = value;
        assert!(pane_open::Request::parse(invalid).is_err());
    }
    assert!(Method::parse(pane_open::METHOD).is_none());
}

#[test]
fn pane_preview_open_acceptance_reports_only_a_correlated_exact_receipt() {
    let target = PaneTarget {
        pane_id: Uuid::from_u128(1),
        run_id: Uuid::from_u128(2),
    };
    let opened = pane_open::Opened(Uuid::from_u128(3));
    let encoded = encode_pane_reply(target, Ok(Reply::ViewOpened(opened))).unwrap();
    let body = parse_pane_reply(&encoded, target).unwrap().unwrap();
    assert_eq!(body, json!({"request_id":opened.0,"status":"view_opened"}));
    assert_eq!(pane_open::Opened::parse(&body), Some(opened));
    for foreign in [
        PaneTarget {
            pane_id: Uuid::from_u128(4),
            ..target
        },
        PaneTarget {
            run_id: Uuid::from_u128(5),
            ..target
        },
    ] {
        assert!(parse_pane_reply(&encoded, foreign).is_none());
    }
    for wrong in [
        json!({"request_id":opened.0,"status":"pending"}),
        json!({"request_id":Uuid::nil(),"status":"view_opened"}),
        json!({"request_id":opened.0,"status":"view_opened","url":"http://localhost:5173"}),
        json!({"request_id":opened.0}),
    ] {
        assert!(pane_open::Opened::parse(&wrong).is_none());
    }
}
