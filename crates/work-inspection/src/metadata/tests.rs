use super::*;
fn skill(header: &str, body: &str) -> String {
    format!("---\n{header}\n---\n{body}")
}
#[test]
fn folded_crlf_and_inert_command_content_are_data() {
    let source = "---\r\nname: sample\r\ndescription: >-\r\n  first\r\n  second\r\n---\r\n!`touch /tmp/never`\r\n";
    let actual = parse(source, Kind::Codex, "other").unwrap();
    assert_eq!(actual.name, "sample");
    assert_eq!(actual.description, "first second");
    assert!(!actual.name_default && !actual.description_default && !actual.nonstandard_name);
    assert_eq!(
        parse(
            &skill("name: sample\ndescription: '!`exec data`'", ""),
            Kind::Codex,
            "x"
        )
        .unwrap()
        .description,
        "!`exec data`"
    );
}
#[test]
fn claude_defaults_are_current_optional_fields_only() {
    let m = parse(
        &skill("unknown: value", "\n First line\nOther"),
        Kind::Claude,
        "MySkill",
    )
    .unwrap();
    assert_eq!(m.name, "MySkill");
    assert_eq!(m.description, "First line");
    assert!(m.name_default && m.description_default && m.nonstandard_name);
    assert!(parse(&skill("unknown: value", "First"), Kind::Codex, "sample").is_err());
    for header in [
        "name: null",
        "name: 123",
        "name: true",
        "name: []",
        "name: {}",
        "description: null",
        "description: 42",
        "description: false",
        "description: []",
    ] {
        assert!(
            parse(&skill(header, "First"), Kind::Claude, "sample").is_err(),
            "{header}"
        );
    }
    assert!(parse(&skill("unknown: value", " \n"), Kind::Claude, "sample").is_err());
}
#[test]
fn duplicates_tags_aliases_merges_and_documents_are_rejected() {
    for header in [
        "name: one\nname: two\ndescription: d",
        "name: one\ndescription: d\nignored: one\nignored: two",
        "name: !include /private/file\ndescription: d",
        "name: one\ndescription: d\nignored: !include /private/file",
        "name: &x one\ndescription: *x",
        "name: one\ndescription: d\nignored: &x [1]",
        "name: one\ndescription: d\n<<: {unknown: value}",
        "[one, description]",
        "!application name: one\ndescription: d",
    ] {
        assert!(
            parse(&skill(header, "text"), Kind::Codex, "sample").is_err(),
            "{header}"
        );
    }
    assert!(
        serde_saphyr::from_str_with_options::<Front>(
            "name: one\ndescription: d\n---\nname: two\ndescription: d",
            options()
        )
        .is_err()
    );
    // The first closing frontmatter delimiter ends YAML; later Markdown is data.
    assert!(
        parse(
            &skill("name: one\ndescription: d", "---\nname: two"),
            Kind::Codex,
            "x"
        )
        .is_ok()
    );
}
#[test]
fn ignored_fields_have_depth_event_and_node_budgets() {
    let deep = format!(
        "name: one\ndescription: d\nignored: {}0{}",
        "[".repeat(20),
        "]".repeat(20)
    );
    assert!(parse(&skill(&deep, ""), Kind::Codex, "x").is_err());
    let wide = format!(
        "name: one\ndescription: d\nignored: [{}]",
        vec!["0"; 1100].join(",")
    );
    assert!(wide.len() < limits::HEADER_BYTES);
    assert!(parse(&skill(&wide, ""), Kind::Codex, "x").is_err());
}
#[test]
fn header_document_and_unicode_field_limits_are_enforced() {
    let max = format!(
        "name: '{}'\ndescription: '{}'",
        "日".repeat(64),
        "本".repeat(1024)
    );
    let accepted = parse(&skill(&max, ""), Kind::Codex, "x").unwrap();
    assert!(accepted.nonstandard_name);
    for (name, desc) in [
        ("日".repeat(65), "d".into()),
        ("a".into(), "本".repeat(1025)),
        (" ".into(), "d".into()),
        ("a".into(), " ".into()),
    ] {
        assert!(
            parse(
                &skill(&format!("name: '{name}'\ndescription: '{desc}'"), ""),
                Kind::Codex,
                "x"
            )
            .is_err()
        );
    }
    let header = format!(
        "name: sample\ndescription: d\n#{}",
        "x".repeat(limits::HEADER_BYTES)
    );
    assert!(parse(&skill(&header, ""), Kind::Codex, "x").is_err());
    assert!(
        parse(
            &skill(
                "name: sample\ndescription: d",
                &"x".repeat(limits::SKILL_BYTES)
            ),
            Kind::Codex,
            "x"
        )
        .is_err()
    );
    for input in [
        "name: sample\ndescription: d",
        "---\nname: sample",
        "---\nname: sample\n---\n\0",
        "---\nname: [invalid\n---\nbody",
    ] {
        assert!(parse(input, Kind::Claude, "x").is_err());
    }
    for name in ["has space", "UPPER", "--x", "x--y", "x-"] {
        assert!(nonstandard(name));
    }
    assert!(!nonstandard("sample-2"));
}
#[test]
fn string_controls_are_rejected_without_diagnostic_snippets() {
    for header in [
        "name: \"a\\u0001\"\ndescription: d",
        "name: a\ndescription: \"b\\u007f\"",
    ] {
        let error = parse(&skill(header, "TOP_SECRET"), Kind::Codex, "x").unwrap_err();
        assert_eq!(error, Error::Invalid);
        assert!(!error.to_string().contains("TOP_SECRET"));
    }
}

#[test]
fn standard_string_tags_are_inert_and_preserve_explicit_types() {
    let text = skill("!!str name: !!str 123\ndescription: !!str true", "");
    let m = parse(&text, Kind::Codex, "sample").unwrap();
    assert_eq!(m.name, "123");
    assert_eq!(m.description, "true");
}
