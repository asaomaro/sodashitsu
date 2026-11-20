use super::*;
use sodashitsu_tasks::machine_operator::project_skill::{Kind, Operation};

#[test]
fn skill_calls_use_only_fixed_selectors_and_keep_the_rpc_id() {
    let catalogue = "10000000-0000-4000-8000-000000000001";
    let item = "10000000-0000-4000-8000-000000000002";
    let read = json!({
        "operation":"skill", "action":"read", "catalogue_id":catalogue,
        "item_id":item, "path":"references/safe.md",
    });
    let mut frames = vec![
        initialize(json!("init"), PROTOCOL),
        notice("notifications/initialized"),
        tool_call(
            1,
            "remote_work",
            json!({"operation":"skill","action":"list","kind":"codex"}),
        ),
        tool_call(
            2,
            "remote_work",
            json!({"operation":"skill","action":"list","kind":"claude"}),
        ),
        tool_call(3, "remote_work", read.clone()),
    ];
    for (key, value) in [
        ("machine_id", json!(catalogue)),
        ("kind", json!("claude")),
        ("path", json!("../neighbor.txt")),
        ("path", json!(null)),
        ("item_id", json!("00000000-0000-0000-0000-000000000000")),
    ] {
        let mut invalid = read.clone();
        invalid[key] = value;
        let id = frames.len() as i64 - 1;
        frames.push(tool_call(id, "remote_work", invalid));
    }

    let mut observed = Vec::new();
    let responses = tool_exchange(frames, |input| {
        let tool::Input::Skill(operation) = input else {
            panic!("expected a skill operation");
        };
        let description = match operation {
            Operation::List(Kind::Codex) => "codex",
            Operation::List(Kind::Claude) => "claude",
            Operation::Read(input) => {
                assert_eq!(input.catalogue_id().to_string(), catalogue);
                assert_eq!(input.item_id().to_string(), item);
                assert_eq!(
                    input.path().as_ref().unwrap().as_str(),
                    "references/safe.md"
                );
                "selected"
            }
        };
        observed.push(description);
        (json!({"case":description}), false)
    });
    assert_eq!(observed, ["codex", "claude", "selected"]);
    assert_eq!(responses.len(), 9);
    for (index, reply) in responses[1..].iter().enumerate() {
        assert_eq!(reply["id"], index + 1);
        assert_eq!(reply["result"]["isError"], index >= 3);
        if index >= 3 {
            assert_eq!(tool_value(reply), json!({"error":"invalid_arguments"}));
        }
    }
}
