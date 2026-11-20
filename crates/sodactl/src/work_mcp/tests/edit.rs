use super::*;
use sodashitsu_workspace_files::{Id, Text, Version, limits, pane_edit};

fn save(text: &str) -> Value {
    json!({
        "operation":"edit","action":"save","path":"notes.md",
        "document_id":EXEC_ID,"version":Version::of(b"original"),"text":text,
    })
}

#[test]
fn escaped_edit_text_round_trips_in_a_single_response() {
    let maximum = "\x1b".repeat(limits::TEXT_BYTES);
    let mut called = Vec::new();
    let responses = tool_exchange(
        vec![
            initialize(json!("init"), PROTOCOL),
            notice("notifications/initialized"),
            tool_call(5, "remote_work", save("")),
            tool_call(6, "remote_work", save(&maximum)),
            tool_call(7, "remote_work", save(&format!("{maximum}z"))),
            tool_call(
                8,
                "remote_work",
                json!({"operation":"edit","action":"read","path":"notes.md"}),
            ),
            tool_call(
                9,
                "remote_work",
                json!({"operation":"edit","action":"status","path":"notes.md","document_id":EXEC_ID}),
            ),
        ],
        |input| {
            let tool::Input::Edit(request) = input else {
                panic!("expected edit request");
            };
            called.push(request.kind());
            let line = request.encode().expect("valid pane request");
            let request = pane_edit::Request::parse(request.kind(), &line).expect("pane roundtrip");
            let value = match request {
                pane_edit::Request::Save {
                    text,
                    version,
                    document_id,
                    path,
                } => {
                    assert_eq!(version, Version::of(b"original"));
                    assert_eq!(document_id.to_string(), EXEC_ID);
                    assert_eq!(path.as_str(), "notes.md");
                    let expected = if called.len() == 1 { "" } else { &maximum };
                    assert!(text.as_str() == expected);
                    json!({"state":"queued","document_id":document_id})
                }
                pane_edit::Request::Read(path) => {
                    assert_eq!(path.as_str(), "notes.md");
                    let expected = pane_edit::Request::Read(path.clone());
                    let pane_reply = pane_edit::Reply::Read {
                        path,
                        document_id: Some(Id::parse(EXEC_ID).unwrap()),
                        version: Version::of(maximum.as_bytes()),
                        text: Text::parse(&maximum).unwrap(),
                    };
                    let line = pane_reply.encode_for(&expected).expect("valid pane reply");
                    let Some(pane_edit::Reply::Read {
                        path,
                        document_id,
                        version,
                        text,
                    }) = pane_edit::Reply::parse_for(&expected, &line)
                    else {
                        panic!("full text must survive the pane frame");
                    };
                    json!({"path":path,"document_id":document_id,"version":version,"text":text})
                }
                pane_edit::Request::Status { path, document_id } => {
                    assert_eq!(path.as_str(), "notes.md");
                    assert_eq!(document_id.to_string(), EXEC_ID);
                    json!({"state":"saved","document_id":document_id})
                }
            };
            (value, false)
        },
    );
    assert_eq!(
        called,
        [
            pane_edit::Kind::Save,
            pane_edit::Kind::Save,
            pane_edit::Kind::Read,
            pane_edit::Kind::Status
        ]
    );
    assert_eq!(
        responses
            .iter()
            .map(|reply| &reply["id"])
            .collect::<Vec<_>>(),
        [
            &json!("init"),
            &json!(5),
            &json!(6),
            &json!(7),
            &json!(8),
            &json!(9)
        ]
    );
    assert_eq!(
        tool_value(&responses[3]),
        json!({"error":"invalid_arguments"})
    );
    let read = tool_value(&responses[4]);
    assert_eq!(read["path"], "notes.md");
    assert_eq!(read["version"], json!(Version::of(maximum.as_bytes())));
    assert_eq!(read["document_id"], EXEC_ID);
    assert!(read["text"].as_str().is_some_and(|text| text == maximum));
    assert_eq!(
        tool_value(&responses[5]),
        json!({"state":"saved","document_id":EXEC_ID})
    );
}

#[test]
fn oversized_notices_and_non_save_requests_are_rejected_before_dispatch() {
    let mut oversized = tool_call(4, "remote_work", save(&"x".repeat(INPUT_BYTES)));
    oversized.as_object_mut().unwrap().remove("id");
    let mut padded = tool_call(
        5,
        "remote_work",
        json!({"operation":"git","action":"status"}),
    );
    let padding_bytes = INPUT_BYTES - padded.to_string().len() - r#","_meta":{"pad":""}"#.len();
    padded["params"]["_meta"] = json!({"pad":"x".repeat(padding_bytes)});
    assert_eq!(padded.to_string().len(), INPUT_BYTES);
    let mut too_large = padded.clone();
    too_large["params"]["_meta"]["pad"] = json!("x".repeat(padding_bytes + 1));
    assert_eq!(too_large.to_string().len(), INPUT_BYTES + 1);
    let wrong_name = tool_call(6, "elsewhere", save(&"x".repeat(INPUT_BYTES)));
    let replies = tool_exchange(
        vec![
            initialize(json!("init"), PROTOCOL),
            notice("notifications/initialized"),
            oversized,
            too_large,
            wrong_name,
            padded,
        ],
        |input| {
            assert!(matches!(
                input,
                tool::Input::Git(project_read::GitObservation::Status)
            ));
            (json!({}), false)
        },
    );
    assert_eq!(replies.len(), 5);
    for reply in &replies[1..4] {
        assert_eq!(reply, &INVALID_FRAME.reply(Value::Null));
    }
    assert_eq!(replies[4]["id"], 5);
}

#[test]
fn edit_arguments_are_strict_and_use_existing_path_id_version_and_text_types() {
    let original = save("normal");
    let mut bad = vec![
        json!({"operation":"edit","action":"read","path":"../other.txt"}),
        json!({"operation":"edit","action":"read","path":"a".repeat(1025)}),
        json!({"operation":"edit","action":"read","path":"notes.md","document_id":EXEC_ID}),
        json!({"operation":"edit","action":"status","path":"notes.md"}),
        json!({"operation":"edit","action":"status","path":"notes.md","document_id":null}),
        json!({"operation":"edit","action":"save","path":"notes.md","document_id":EXEC_ID,"text":""}),
    ];
    for (field, value) in [
        ("document_id", json!("00000000-0000-0000-0000-000000000000")),
        ("version", json!("A".repeat(64))),
        ("text", json!("ab\0cd")),
        ("machine_id", json!("another host")),
    ] {
        let mut arguments = original.clone();
        arguments[field] = value;
        bad.push(arguments);
    }
    let mut frames = vec![
        initialize(json!("init"), PROTOCOL),
        notice("notifications/initialized"),
    ];
    frames.extend(
        bad.into_iter()
            .enumerate()
            .map(|(i, value)| tool_call(i as i64, "remote_work", value)),
    );
    let replies = tool_exchange(frames, |_| panic!("invalid edit crossed the exchange"));
    for reply in &replies[1..] {
        assert_eq!(reply["result"]["isError"], true);
        assert_eq!(tool_value(reply), json!({"error":"invalid_arguments"}));
    }
}
