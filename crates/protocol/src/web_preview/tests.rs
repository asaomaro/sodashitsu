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
