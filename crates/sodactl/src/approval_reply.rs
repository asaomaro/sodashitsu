//! Respond once to the graph approval delivered to this running pane.
use crate::Failure;
use serde_json::json;
use sodashitsu_protocol::pane_invocation::{
    approval_reply::{Decision, Request},
    parse_id,
};
use std::{
    ffi::OsString,
    io::{self, Write},
};

const USAGE: &str = "Usage: sodactl agent reply-approval REQUEST approve|cancel";

fn parse(args: &[OsString]) -> Result<Request, Failure> {
    let [id, decision] = args else {
        return Err(Failure::input(USAGE));
    };
    let id = id
        .to_str()
        .and_then(parse_id)
        .ok_or_else(|| Failure::input("REQUEST must be a canonical UUID"))?;
    let decision = decision
        .to_str()
        .and_then(Decision::parse)
        .ok_or_else(|| Failure::input(USAGE))?;
    Request::new(id, decision).ok_or_else(|| Failure::input(USAGE))
}

#[cfg(target_os = "linux")]
fn write_reply(request: Request) -> Result<(), Failure> {
    use sodashitsu_protocol::pane_invocation::approval_reply::Outcome;

    let outcome = crate::pane_invocation::linux::call_approval_reply(request)?;
    match outcome {
        Outcome::Written => Ok(()),
        Outcome::Unwritten => Err(failure("InputUnwritten", "no approval key was written")),
        Outcome::Unknown => Err(failure(
            "OutcomeUnknown",
            "the approval result could not be confirmed",
        )),
    }
}

#[cfg(not(target_os = "linux"))]
fn write_reply(_request: Request) -> Result<(), Failure> {
    Err(failure(
        "ApprovalUnavailable",
        "approval replies require a current Linux pane",
    ))
}

pub(super) fn failure(name: &'static str, message: &str) -> Failure {
    Failure {
        name,
        message: message.into(),
        code: 1,
    }
}

pub(super) fn matches(args: &[OsString]) -> bool {
    matches!(args, [group, command, ..] if group == "agent" && command == "reply-approval")
}

pub(super) fn run(args: &[OsString]) -> Result<(), Failure> {
    if matches!(args, [option] if option == "--help") {
        return writeln!(io::stdout().lock(), "{USAGE}").map_err(Failure::io);
    }
    let request = parse(args)?;
    write_reply(request)?;
    let reply = json!({"ok":true,"request_id":request.id(),"decision":request.decision().as_str()});
    let mut output = io::stdout().lock();
    writeln!(output, "{reply}").map_err(Failure::io)?;
    output.flush().map_err(Failure::io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_reply_uses_an_exact_request_and_rejects_arbitrary_keys() {
        let id = "a1cb70fe-9fb7-4728-81a2-65f6d855d87a";
        let args = |words: &[&str]| words.iter().map(OsString::from).collect::<Vec<_>>();
        let request = parse(&args(&[id, "cancel"])).unwrap();
        assert_eq!(request.id().to_string(), id);
        assert_eq!(request.decision(), Decision::Cancel);
        for invalid in [
            vec!["a1cb", "approve"],
            vec![id, "enter"],
            vec![id, "approve", "enter"],
            vec![id, "cancel", "--url", "http://localhost:7780"],
        ] {
            assert_eq!(parse(&args(&invalid)).unwrap_err().code, 2);
        }
    }
}
