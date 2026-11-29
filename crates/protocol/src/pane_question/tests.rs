use super::*;
use serde_json::json;

#[test]
fn terminal_single_choice_classifies_only_its_visible_plain_form() {
    let plain = |options| {
        json!({
            "title":"Choose", "intro":"Intro",
            "questions":[{"id":"choice","label":"Choice","help":"Hint","required":true,
                "type":"single","options":options}]
        })
    };
    let options = |count| {
        (1..=count)
            .map(
                |index| json!({"value":format!("choice{index}"),"label":format!("Option {index}")}),
            )
            .collect::<Vec<_>>()
    };
    let supports = |value: Value| {
        Form::parse(value.to_string().as_bytes())
            .unwrap()
            .is_terminal_single_choice()
    };
    assert!(supports(plain(options(1))));
    assert!(supports(plain(options(9))));
    assert!(!supports(plain(options(10))));
    assert!(!supports(fixture()));
    let form = parse(&plain(options(9))).unwrap();
    let view = form.terminal_single_choice().unwrap();
    assert_eq!(view.title, "Choose");
    assert_eq!(view.intro, Some("Intro"));
    assert_eq!(view.question_id, "choice");
    assert_eq!(view.label, "Choice");
    assert_eq!(view.help, Some("Hint"));
    assert_eq!(
        view.choices()
            .map(|choice| (choice.value.to_owned(), choice.label.to_owned()))
            .collect::<Vec<_>>(),
        (1..=9)
            .map(|index| (format!("choice{index}"), format!("Option {index}")))
            .collect::<Vec<_>>()
    );
    for (key, extra) in [
        ("type", json!("multi")),
        ("required", json!(false)),
        ("show_if", json!({"choice":"choice1"})),
        ("preview", json!("side")),
        ("thumb", json!(64)),
    ] {
        let mut form = plain(options(2));
        form["questions"][0][key] = extra;
        assert!(!supports(form), "{key}");
    }
    for key in ["code", "lang", "group"] {
        let mut form = plain(options(2));
        form["questions"][0]["options"][0][key] = json!("extra");
        assert!(!supports(form), "{key}");
    }
}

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

const CONDITIONS_FIXTURE: &str = include_str!("../../../../fixtures/questions/conditions.json");

#[test]
fn conditions_follow_the_definition_order_and_only_use_accepted_answers() {
    let cases: Value = serde_json::from_str(CONDITIONS_FIXTURE).unwrap();
    let form = parse(&cases["form"]).unwrap();
    for case in cases["cases"].as_array().unwrap() {
        let outcome = form.answer_outcome(case["answers"].clone()).unwrap();
        form.check_outcome(&outcome).unwrap();
        let encoded = outcome.encode().unwrap();
        let result: Value = serde_json::from_slice(&encoded).unwrap();
        let mut expected = case["answers"].clone();
        if let Some(detail) = expected.get_mut("detail") {
            *detail = json!(detail.as_str().unwrap().trim_end());
        }
        assert_eq!(result["answers"], expected, "{}", case["name"]);
        for question in form.0.questions.iter().filter(|question| {
            !case["visible"]
                .as_array()
                .unwrap()
                .iter()
                .any(|id| id == &question.id)
        }) {
            let mut hidden = case["answers"].clone();
            let value = case["draft"]
                .get(&question.id)
                .cloned()
                .unwrap_or(json!("stale"));
            hidden[&question.id] = value;
            assert!(matches!(form.answer_outcome(hidden), Err(Error::Invalid)));
        }
        if let Outcome::Answered { edited, .. } = outcome {
            assert_eq!(json!(edited), case["edited"]);
        }
        if let Some(id) = case["emptyOptionalText"].as_str() {
            let mut explicit = case["answers"].clone();
            explicit[id] = json!("");
            assert!(form.answer_outcome(explicit.clone()).is_ok());
            explicit["tag_follow"] = json!("must still be hidden");
            assert!(matches!(form.answer_outcome(explicit), Err(Error::Invalid)));
        }
    }

    let mut missing = cases["cases"][1]["answers"].clone();
    missing.as_object_mut().unwrap().remove("follow");
    assert!(matches!(form.answer_outcome(missing), Err(Error::Invalid)));
}

#[test]
fn conditions_normalize_string_candidates_and_reject_invalid_types_and_ids() {
    let mut raw = fixture();
    raw["questions"][2]["show_if"] = json!({"mode":"fast"});
    let canonical = serde_json::to_value(parse(&raw).unwrap()).unwrap();
    assert_eq!(
        canonical["questions"][2]["show_if"],
        json!({"mode":["fast"]})
    );
    for invalid in [
        Value::Null,
        json!(["mode"]),
        json!({"unknown":"fast"}),
        json!({"mode":null}),
        json!({"mode":42}),
        json!({"mode":[]}),
        json!({"mode":["fast", 42]}),
    ] {
        raw["questions"][2]["show_if"] = invalid;
        assert!(
            matches!(parse(&raw), Err(Error::Invalid)),
            "{}",
            raw["questions"][2]["show_if"]
        );
    }
}

#[test]
fn attachment_origins_are_typed_and_stay_out_of_the_browser_form() {
    let mut input = fixture();
    input["questions"][0]["preview"] = json!("side");
    input["questions"][0]["thumb"] = json!(128);
    input["questions"][0]["options"][0]["image"] = json!("HTTPS://img.example.invalid/asset.png");
    input["questions"][0]["options"][0]["audio"] = json!("./local.wav");
    input["questions"][0]["options"][0]["code"] = json!("@@ Hello\n+<span>literal</span>\n");
    input["questions"][0]["options"][0]["lang"] = json!("diff");
    input["questions"][1]["options"][0]["image"] = json!("data:image/png;base64,YQ==");
    input["view"] = json!([
        "report.md",
        { "file": "~/local.html", "title": "HTML" },
        { "text": "# heading", "title": "Plain", "raw": true }
    ]);
    let source = Definition::parse(&serde_json::to_vec(&input).unwrap()).unwrap();
    let (form, sources) = source.into_parts();
    let wire = serde_json::to_value(form).unwrap();
    assert_eq!(
        wire["questions"][0]["options"][0]["code"],
        input["questions"][0]["options"][0]["code"]
    );
    assert_eq!(wire["questions"][0]["thumb"], 128);
    assert!(wire.get("view").is_none());
    for sensitive in [
        "img.example.invalid",
        "./local.wav",
        "data:image/png",
        "report.md",
        "~/local.html",
        "# heading",
    ] {
        assert!(!wire.to_string().contains(sensitive), "{sensitive}");
    }
    assert_eq!(sources.choices.len(), 2);
    assert_eq!(sources.choices[0].question, "mode");
    assert_eq!(sources.choices[0].choice, "fast");
    assert!(
        matches!(&sources.choices[0].image, Some(Reference::Https(url)) if url.ends_with("/asset.png"))
    );
    assert!(
        matches!(&sources.choices[0].audio, Some(Reference::File(path)) if path == "./local.wav")
    );
    assert!(
        matches!(&sources.choices[1].image, Some(Reference::Data(data)) if data.ends_with("YQ=="))
    );
    assert_eq!(sources.views.len(), 3);
    assert!(matches!(&sources.views[0].body, ViewBody::File(path) if path == "report.md"));
    assert!(matches!(&sources.views[2].body, ViewBody::Text(text) if text == "# heading"));
    assert_eq!(sources.views[2].title.as_deref(), Some("Plain"));
    assert!(sources.views[2].raw);
    assert!(Form::parse(&serde_json::to_vec(&input).unwrap()).is_err());
}

#[test]
fn attachment_input_rejects_ambiguous_views_paths_and_wrong_field_shapes() {
    for view in [
        Value::Null,
        json!([]),
        json!(vec!["file"; 9]),
        json!({ "file": "file.txt", "text": "extra" }),
        json!({ "text": "text", "title": null }),
        json!({ "file": "file.txt", "raw": null }),
        json!({ "file": "https://example.invalid/file" }),
        json!({ "text": "valid", "unknown": true }),
    ] {
        let mut input = fixture();
        input["view"] = view;
        assert!(Definition::parse(&serde_json::to_vec(&input).unwrap()).is_err());
    }
    for (key, value) in [
        ("image", json!("//host/share")),
        ("image", json!("/\\host/share")),
        ("image", json!("http://example.invalid/image")),
        ("image", json!("media:server-assigned")),
        ("image", json!("a\0.png")),
        ("image", json!(3)),
        ("audio", json!("https://example.invalid/audio.wav")),
    ] {
        let mut input = fixture();
        input["questions"][0]["options"][0][key] = value;
        assert!(Definition::parse(&serde_json::to_vec(&input).unwrap()).is_err());
    }
}

#[test]
fn code_uses_the_scalar_limit_and_form_size_independently_of_the_answer_limit() {
    let mut input = fixture();
    input["questions"][0]["options"][0]["code"] = json!("📃".repeat(CODE_CHARACTERS));
    let form = parse(&input).unwrap();
    let line = Open::new(100, form).unwrap().encode().unwrap();
    assert!(line.len() > ANSWER_BYTES);
    assert!(Open::parse(&line).is_ok());
    input["questions"][0]["options"][0]["code"] = json!("📃".repeat(CODE_CHARACTERS + 1));
    assert!(parse(&input).is_err());
    input["questions"][0]["options"][0]["code"] = json!("📃".repeat(CODE_CHARACTERS));
    input["questions"][0]["options"][1]["code"] = json!("📃".repeat(CODE_CHARACTERS));
    assert!(matches!(parse(&input), Err(Error::Limit)));
}

#[test]
fn parses_three_kinds_and_preserves_valid_answers_through_cli_result() {
    let form = parse(&fixture()).unwrap();
    let input = json!({"mode":"fast","areas":["two","one"],"text":"<literal>\n通常の内容"});
    let answers = form.answers(input.clone()).unwrap();
    let result = Outcome::Answered {
        answers,
        edited: Vec::new(),
        other: Default::default(),
        comments: Default::default(),
        note: None,
    }
    .encode()
    .unwrap();
    assert!(result.ends_with(b"\n"));
    let decoded = Outcome::parse(&result).unwrap();
    let Outcome::Answered {
        answers, edited, ..
    } = decoded
    else {
        panic!("wrong outcome");
    };
    assert!(edited.is_empty());
    form.check_answers(&answers).unwrap();
    assert_eq!(serde_json::to_value(answers).unwrap(), input);

    let open = Open::new(100, form).unwrap().encode().unwrap();
    let (timeout, form, sources) = Open::parse(&open).unwrap().into_parts();
    assert_eq!(timeout, 100);
    assert!(sources.is_empty());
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
    let direct: serde_json::Map<String, Value> = (0..12)
        .map(|id| {
            (
                format!("q{id}"),
                json!(format!("x{}", "\n".repeat(TEXT_BYTES - 1))),
            )
        })
        .collect();
    assert!(matches!(
        form.answers(Value::Object(direct.clone())),
        Err(Error::Limit)
    ));
    let answers: Answers = serde_json::from_value(Value::Object(direct)).unwrap();
    assert!(matches!(form.check_answers(&answers), Err(Error::Limit)));
    assert!(matches!(
        Outcome::Answered {
            answers,
            edited: Vec::new(),
            other: Default::default(),
            comments: Default::default(),
            note: None
        }
        .encode(),
        Err(Error::Limit)
    ));
}

fn structured() -> Value {
    let mut value = fixture();
    value["questions"].as_array_mut().unwrap().extend([
        json!({"id":"draft","label":"文面","type":"edit","required":false,
            "text":"意見\n", "rows": 3, "mono": false}),
        json!({"id":"order","label":"順位","type":"rank","required":true,
            "options":[{"value":"a","label":"A"},{"value":"b","label":"B"}],
            "default":["b", "a"]}),
        json!({"id":"plan","label":"割当","type":"table","required":true,
            "options":[{"value":"a","label":"A"},{"value":"b","label":"B"}],
            "rows":[{"value":"top","label":"先頭","default":"a"},{"value":"last","label":"末尾"}],
            "default":"b","row_label":"作業","pick_label":"候補"}),
    ]);
    value
}

fn structured_answers() -> Value {
    json!({
        "mode":"slow", "areas":["two"], "draft":"修正文\n末尾　\t",
        "order":["a", "b"], "plan":{"top":"b", "last":"a"}
    })
}

#[test]
fn structured_questions_round_trip_and_validate_order_rows_and_editing() {
    let def = structured();
    let form = parse(&def).unwrap();
    let open = Open::new(100, form).unwrap().encode().unwrap();
    let (_, form, _) = Open::parse(&open).unwrap().into_parts();
    assert_eq!(serde_json::to_value(&form).unwrap(), def);
    let mut expected = structured_answers();
    expected["draft"] = json!("修正文\n末尾");
    let answer = form.answers(structured_answers()).unwrap();
    assert_eq!(serde_json::to_value(answer).unwrap(), expected);

    for (key, value) in [
        ("draft", json!(["text"])),
        ("draft", json!("不可\r")),
        ("order", json!(["a"])),
        ("order", json!(["a", "a"])),
        ("order", json!(["a", "c"])),
        ("plan", json!({"top":"a"})),
        ("plan", json!({"top":"a","last":"a","new":"b"})),
        ("plan", json!({"top":"b","last":"not_option"})),
    ] {
        let mut input = structured_answers();
        input[key] = value;
        assert!(matches!(form.answers(input), Err(Error::Invalid)), "{key}");
    }
    let mut blank = structured_answers();
    blank["draft"] = json!("\t　");
    let cleared = form.answers(blank.clone()).unwrap();
    assert_eq!(serde_json::to_value(cleared).unwrap()["draft"], "");
    blank.as_object_mut().unwrap().remove("draft");
    assert!(matches!(form.answers(blank), Err(Error::Invalid)));

    let mut required = def;
    required["questions"][3]["required"] = json!(true);
    let mut blank = structured_answers();
    blank["draft"] = json!("\n　");
    assert!(matches!(
        parse(&required).unwrap().answers(blank),
        Err(Error::Invalid)
    ));
}

#[test]
fn rejects_mismatched_structured_fields_defaults_and_duplicate_rows() {
    for (index, key, value) in [
        (2, "rows", json!(4)),
        (3, "rows", json!(0)),
        (3, "rows", json!(61)),
        (3, "mono", Value::Null),
        (4, "default", json!(["a", "a"])),
        (4, "default", json!("a")),
        (5, "default", json!("missing")),
        (5, "rows", json!([])),
        (
            5,
            "rows",
            json!([{"value":"r","label":"R","default":"missing"}]),
        ),
        (
            5,
            "rows",
            json!([{"value":"r","label":"R"},{"value":"r","label":"Duplicate"}]),
        ),
    ] {
        let mut input = structured();
        input["questions"][index][key] = value;
        assert!(
            matches!(parse(&input), Err(Error::Invalid)),
            "{index}:{key}"
        );
    }
}

#[test]
fn checks_edit_scalar_count_and_serialized_aggregate_independently() {
    let mut def = structured();
    let maximum = "🗾".repeat(EDIT_CHARACTERS);
    def["questions"][3]["text"] = json!(maximum);
    let form = parse(&def).unwrap();
    let mut input = structured_answers();
    input["draft"] = json!(maximum);
    let answer = form.answers(input.clone()).unwrap();
    assert_eq!(serde_json::to_value(answer).unwrap(), input);
    input["draft"] = json!("a".repeat(EDIT_CHARACTERS + 1));
    assert!(matches!(form.answers(input), Err(Error::Invalid)));

    let mut another = def["questions"][3].clone();
    another["id"] = json!("another");
    let mut blank_def = def.clone();
    let fields = blank_def["questions"].as_array_mut().unwrap();
    for index in 0..6 {
        let mut field = another.clone();
        field["id"] = json!(format!("another{index}"));
        fields.push(field);
    }
    assert!(matches!(parse(&blank_def), Err(Error::Limit)));
    another["text"] = json!("");
    def["questions"].as_array_mut().unwrap().push(another);
    let form = parse(&def).unwrap();
    let mut input = structured_answers();
    input["draft"] = json!(maximum);
    input["another"] = json!(maximum);
    assert!(matches!(form.answers(input), Err(Error::Limit)));
}

#[test]
fn maximum_number_of_defined_table_rows_and_choices_fit_the_json_node_limit() {
    let options: Vec<_> = (0..CHOICE_COUNT)
        .map(|index| json!({"value": format!("c{index}"), "label": "Choice"}))
        .collect();
    let rows: Vec<_> = (0..CHOICE_COUNT)
        .map(|index| json!({"value": format!("r{index}"), "label": "Row", "default": "c0"}))
        .collect();
    let questions: Vec<_> = (0..QUESTION_COUNT)
        .map(|index| json!({
            "type": "table", "id": format!("t{index}"), "label": "Table", "required": true,
            "options": options, "rows": rows, "default": "c0", "row_label": "Rows", "pick_label": "Pick"
        }))
        .collect();
    let definition = json!({"title": "Tables", "questions": questions});
    assert!(definition.to_string().len() < FORM_BYTES);
    let form = parse(&definition).unwrap();
    let line = Open::new(100, form).unwrap().encode().unwrap();
    assert!(Open::parse(&line).is_ok());
}

#[test]
fn outcome_links_edited_ids_to_the_canonical_responses_and_current_form() {
    let form = parse(&structured()).unwrap();
    let result = form.answer_outcome(structured_answers()).unwrap();
    let wire = result.encode().unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&wire).unwrap()["edited"],
        json!(["draft"])
    );
    let received = Outcome::parse(&wire).unwrap();
    form.check_outcome(&received).unwrap();

    let mut input = structured_answers();
    input["draft"] = json!("意見\t");
    let same = form.answer_outcome(input).unwrap();
    let same_wire = serde_json::from_slice::<Value>(&same.encode().unwrap()).unwrap();
    assert!(same_wire.get("edited").is_none());
    assert_eq!(same_wire["answers"]["draft"], "意見");
    form.check_outcome(&same).unwrap();

    let mut forged: Value = serde_json::from_slice(&wire).unwrap();
    forged.as_object_mut().unwrap().remove("edited");
    let mut raw = forged.to_string();
    raw.push('\n');
    assert!(
        form.check_outcome(&Outcome::parse(raw.as_bytes()).unwrap())
            .is_err()
    );
    forged["edited"] = json!(["draft", "draft"]);
    let mut raw = forged.to_string();
    raw.push('\n');
    assert!(matches!(
        Outcome::parse(raw.as_bytes()),
        Err(Error::Invalid)
    ));
}

#[test]
fn shared_text_fixture_defaults_visibility_supplements_and_canonical_result() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../fixtures/questions/text-form.json"
    ))
    .unwrap();
    let form = parse(&fixture["form"]).unwrap();
    assert!(form.is_terminal_text());
    assert_eq!(
        serde_json::to_value(form.initial_submission().answers).unwrap(),
        fixture["initial"]
    );
    assert_eq!(
        serde_json::to_value(form.visible_ids(&form.initial_submission())).unwrap(),
        fixture["initial_visible"]
    );
    let submission: Submission = serde_json::from_value(fixture["submission"].clone()).unwrap();
    assert_eq!(
        serde_json::to_value(form.visible_ids(&submission)).unwrap(),
        fixture["visible"]
    );
    let outcome = form.submission_outcome(submission).unwrap();
    assert_eq!(serde_json::to_value(&outcome).unwrap(), fixture["outcome"]);
    form.check_outcome(&Outcome::parse(&outcome.encode().unwrap()).unwrap())
        .unwrap();
    for invalid in fixture["invalid_submissions"].as_array().unwrap() {
        let submission: Submission = serde_json::from_value(invalid.clone()).unwrap();
        assert!(form.submission_outcome(submission).is_err());
    }
}

#[test]
fn supplement_rejects_hidden_unknown_null_and_over_budget_values() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../fixtures/questions/text-form.json"
    ))
    .unwrap();
    let form = parse(&fixture["form"]).unwrap();
    let mut input = fixture["submission"].clone();
    input["other"]["missing"] = json!("value");
    assert!(
        form.submission_outcome(serde_json::from_value(input).unwrap())
            .is_err()
    );
    let mut input = fixture["submission"].clone();
    input["answers"]["mode"] = json!("a");
    input["other"].as_object_mut().unwrap().remove("mode");
    assert!(
        form.submission_outcome(serde_json::from_value(input).unwrap())
            .is_err()
    );
    let mut input = fixture["submission"].clone();
    input["note"] = Value::Null;
    assert!(serde_json::from_value::<Submission>(input).is_err());
    let mut input = fixture["submission"].clone();
    input["note"] = json!("x".repeat(TEXT_BYTES + 1));
    assert!(
        form.submission_outcome(serde_json::from_value(input).unwrap())
            .is_err()
    );
}

#[test]
fn encoded_submission_budget_is_exact_with_and_without_supplements() {
    let form = parse(&json!({
        "title":"Encoded boundary", "note":true, "comments":true,
        "questions":(0..6).map(|i| json!({"id":format!("q{i}"),"label":"Edit","type":"edit","required":true})).chain(std::iter::once(json!({"id":"extra","label":"Extra","type":"multi","required":false,"allow_other":true,"options":[{"value":"known","label":"Known"}]}))).collect::<Vec<_>>()
    })).unwrap();
    for with_note in [false, true] {
        let mut submission = Submission::default();
        // Newlines exercise JSON escaping: each input byte occupies two wire bytes.
        for i in 0..5 {
            submission.answers.0.insert(
                format!("q{i}"),
                Answer::Text(format!("{}x", "\n".repeat(3999))),
            );
        }
        if with_note {
            submission.note = Some("n".repeat(1024));
            submission.other.insert("extra".into(), "free value".into());
            submission.comments.insert("q0".into(), "comment".into());
        }
        submission
            .answers
            .0
            .insert("q5".into(), Answer::Text(String::new()));
        let current = serde_json::to_vec(&submission).unwrap().len() - 12;
        let fill = ANSWER_BYTES - current;
        assert!(fill <= EDIT_CHARACTERS);
        submission
            .answers
            .0
            .insert("q5".into(), Answer::Text("x".repeat(fill)));
        assert_eq!(
            serde_json::to_vec(&submission).unwrap().len() - 12,
            ANSWER_BYTES
        );
        if !with_note {
            // The answers-only encoding retains the old 48 KiB limit exactly.
            assert_eq!(
                serde_json::to_vec(&submission.answers).unwrap().len(),
                ANSWER_BYTES
            );
        }
        let outcome = form.submission_outcome(submission.clone()).unwrap();
        assert!(outcome.encode().unwrap().len() <= RESULT_LINE_BYTES);
        form.check_outcome(&outcome).unwrap();
        submission
            .answers
            .0
            .insert("q5".into(), Answer::Text("x".repeat(fill + 1)));
        assert_eq!(
            serde_json::to_vec(&submission).unwrap().len() - 12,
            ANSWER_BYTES + 1
        );
        assert!(matches!(
            form.submission_outcome(submission),
            Err(Error::Limit)
        ));
    }
}
