use super::*;

fn request() -> Request {
    Request::new(
        "a1cb70fe-9fb7-4728-81a2-65f6d855d87a".parse().unwrap(),
        Decision::Approve,
    )
    .unwrap()
}

#[test]
fn accepts_only_an_exact_id_and_one_of_the_two_single_byte_decisions() {
    let current = request();
    assert_eq!(Request::parse(&current.parameters()), Some(current));
    assert_eq!(current.id(), request().id);
    assert_eq!(current.decision().byte(), 0x0d);
    assert_eq!(Decision::Cancel.byte(), 0x1b);

    for invalid in [
        json!({"request_id":"a1cb","decision":"approve"}),
        json!({"request_id":Uuid::nil(),"decision":"cancel"}),
        json!({"request_id":current.id.to_string().to_uppercase(),"decision":"cancel"}),
        json!({"request_id":current.id,"decision":"enter"}),
        json!({"request_id":current.id,"keys":["enter"]}),
        json!({"request_id":current.id,"decision":"approve","pane_id":current.id}),
    ] {
        assert_eq!(Request::parse(&invalid), None, "{invalid}");
    }
    let line = format!(
        "{{\"version\":1,\"params\":{{\"request_id\":\"{}\",\"decision\":\"approve\",\"decision\":\"cancel\"}}}}\n",
        current.id
    );
    assert!(parse_line(line.as_bytes()).is_none());
}

#[test]
fn receipts_bind_the_id_decision_and_exact_written_byte() {
    let current = request();
    for outcome in [Outcome::Written, Outcome::Unwritten, Outcome::Unknown] {
        let line = outcome.encode(current);
        assert_eq!(Outcome::parse(&line, current), Some(outcome));
        let wrong_id = Request::new(Uuid::from_u128(5), current.decision).unwrap();
        let wrong_decision = Request::new(current.id, Decision::Cancel).unwrap();
        assert_eq!(Outcome::parse(&line, wrong_id), None);
        assert_eq!(Outcome::parse(&line, wrong_decision), None);
    }

    let mut value = parse_line(&Outcome::Written.encode(current)).unwrap();
    for count in [0, 2] {
        value["result"]["bytes"] = json!(count);
        assert_eq!(Outcome::parse(&encode(value.clone()), current), None);
    }
    value["result"]["outcome"] = json!("partial");
    assert_eq!(Outcome::parse(&encode(value), current), None);
    let mut unwritten = parse_line(&Outcome::Unwritten.encode(current)).unwrap();
    unwritten["result"]["bytes"] = json!(0);
    assert_eq!(Outcome::parse(&encode(unwritten), current), None);
    let written = Outcome::Written.encode(current);
    let duplicate = String::from_utf8(written.clone())
        .unwrap()
        .replace("\"bytes\":1", "\"bytes\":1,\"bytes\":1");
    assert_eq!(Outcome::parse(duplicate.as_bytes(), current), None);
    assert_eq!(Outcome::parse(&written[..written.len() - 1], current), None);
}
