use super::*;
use serde_json::json;

fn fixture() -> Value {
    json!({
        "title":"設定を選ぶ", "intro":"一行目\n二行目",
        "questions":[
            {"id":"mode","label":"動作","type":"single","required":true,
             "options":[{"value":"fast","label":"短時間"},{"value":"slow","label":"詳細"}]},
            {"id":"areas","label":"範囲","type":"multi","required":true,
             "options":[{"value":"one","label":"一"},{"value":"two","label":"二"}]},
            {"id":"text","label":"補足","type":"text","required":false}
        ]
    })
}

fn parse(value: &Value) -> Result<Form> {
    Form::parse(&serde_json::to_vec(value).unwrap())
}

#[test]
fn parses_three_kinds_and_preserves_valid_answers_through_cli_result() {
    let form = parse(&fixture()).unwrap();
    let input = json!({"mode":"fast","areas":["two","one"],"text":"<literal>\n通常の内容"});
    let answers = form.answers(input.clone()).unwrap();
    let result = Outcome::Answered { answers }.encode().unwrap();
    assert!(result.ends_with(b"\n"));
    let decoded = Outcome::parse(&result).unwrap();
    let Outcome::Answered { answers } = decoded else {
        panic!("wrong outcome");
    };
    form.check_answers(&answers).unwrap();
    assert_eq!(serde_json::to_value(answers).unwrap(), input);

    let open = Open::new(100, form).unwrap().encode().unwrap();
    let (timeout, form) = Open::parse(&open).unwrap().into_parts();
    assert_eq!(timeout, 100);
    assert_eq!(serde_json::to_value(form).unwrap(), fixture());
}

#[test]
fn definitions_reject_missing_and_duplicate_ids_unknown_fields_and_invalid_choices() {
    for (index, key, value) in [
        (0, "required", Value::Null),
        (0, "type", json!("edit")),
        (0, "id", json!("注意")),
        (1, "id", json!("mode")),
        (1, "options", json!([])),
        (2, "options", json!([])),
        (2, "help", Value::Null),
        (2, "label", json!("")),
        (2, "file", json!("/etc/passwd")),
    ] {
        let mut value_ = fixture();
        value_["questions"][index][key] = value;
        assert!(parse(&value_).is_err(), "{index}:{key}");
    }
    let mut repeated = fixture();
    repeated["questions"][0]["options"][1]["value"] = json!("fast");
    assert!(parse(&repeated).is_err());
    let mut url = fixture();
    url["source_url"] = json!("https://example.invalid/");
    assert!(parse(&url).is_err());
    let valid = fixture().to_string();
    let duplicate = valid.replacen('{', r#"{"title":"duplicate","#, 1);
    assert!(Form::parse(valid.as_bytes()).is_ok());
    assert!(matches!(
        Form::parse(duplicate.as_bytes()),
        Err(Error::Invalid)
    ));
    assert!(matches!(Form::parse(&[0xff]), Err(Error::Invalid)));
}

#[test]
fn answers_enforce_types_choices_required_and_escaping_limits() {
    let form = parse(&fixture()).unwrap();
    for wrong in [
        json!({}),
        json!({"mode":"bad","areas":["one"]}),
        json!({"mode":"fast","areas":[]}),
        json!({"mode":"fast","areas":["one","one"]}),
        json!({"mode":"fast","areas":"one"}),
        json!({"mode":"fast","areas":["one"],"other":"field"}),
        json!({"mode":"fast","areas":["one"],"text":[]}),
        json!({"mode":"fast","areas":["one"],"text":"\u{001b}"}),
        json!({"mode":"fast","areas":["one"],"text":"界".repeat(684)}),
    ] {
        assert!(form.answers(wrong).is_err());
    }
    assert!(form.answers(json!({"mode":"slow","areas":["one"]})).is_ok());

    let mut required = fixture();
    required["questions"][2]["required"] = json!(true);
    let required = parse(&required).unwrap();
    assert!(
        required
            .answers(json!({"mode":"slow","areas":["one"],"text":" \t"}))
            .is_err()
    );
    assert!(
        required
            .answers(json!({"mode":"slow","areas":["one"],"text":"x".repeat(TEXT_BYTES)}))
            .is_ok()
    );

    let form = parse(&json!({"title":"cap","questions": (0..10).map(|id| {
        json!({"id":format!("q{id}"),"label":"reply","type":"text","required":true})
    }).collect::<Vec<_>>()}))
    .unwrap();
    let answers = (0..10)
        .map(|id| (format!("q{id}"), json!("x\n".repeat(400))))
        .collect();
    assert!(matches!(
        form.answers(Value::Object(answers)),
        Err(Error::Limit)
    ));
}

#[test]
fn deadline_and_line_framing_reject_outside_current_contract() {
    assert!(valid_timeout(DEFAULT_TIMEOUT_MS));
    assert!(valid_timeout(600_000));
    assert!(!valid_timeout(600_001));
    assert!(!valid_timeout(99));
    assert!(matches!(
        Form::parse(&vec![b' '; FORM_BYTES + 1]),
        Err(Error::Limit)
    ));
    for bad in [
        &b"{\"status\":\"timeout\"}"[..],
        &b"{\"status\":\"timeout\",\"other\":0}\n"[..],
        &b"{\"status\":\"timeout\"}\n\n"[..],
    ] {
        assert!(Outcome::parse(bad).is_err());
    }
    let timeout = Outcome::Timeout {}.encode().unwrap();
    assert!(matches!(Outcome::parse(&timeout), Ok(Outcome::Timeout {})));
    let unavailable = b"{\"status\":\"unavailable\",\"reason\":\"no_screen\"}\n";
    assert!(matches!(
        Outcome::parse(unavailable),
        Ok(Outcome::Unavailable {
            reason: Unavailable::NoScreen
        })
    ));
}

#[test]
fn directly_decoded_answers_cannot_bypass_the_size_limit() {
    let form = parse(&json!({"title":"cap","questions": (0..12).map(|id| {
        json!({"id":format!("q{id}"),"label":"reply","type":"text","required":true})
    }).collect::<Vec<_>>()}))
    .unwrap();
    let direct = (0..12)
        .map(|id| (format!("q{id}"), json!("x".repeat(680))))
        .collect();
    let answers: Answers = serde_json::from_value(Value::Object(direct)).unwrap();
    assert!(matches!(form.check_answers(&answers), Err(Error::Limit)));
    assert!(matches!(
        Outcome::Answered { answers }.encode(),
        Err(Error::Limit)
    ));
}
