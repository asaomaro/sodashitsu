use super::{
    Failure, USAGE,
    linux::{Client, failure, print, unsigned, utf8, version_from},
};
use serde_json::{Value, json};
use sodashitsu_display::Name;
use sodashitsu_protocol::pane_invocation::display::{
    Operation, WAIT_DEFAULT_MS, WAIT_MAX_MS, WAIT_MIN_MS, WAIT_NAMES, Wait,
};
use std::{
    ffi::{OsStr, OsString},
    time::Duration,
};
use tokio::time::{Instant, sleep};

const BUDGET: Duration = Duration::from_secs(5);
const RECONNECT: Duration = Duration::from_secs(5);

pub(super) fn wait_timeout(arg: &OsStr) -> Result<u64, Failure> {
    let value = unsigned(arg)?;
    if !(WAIT_MIN_MS..=WAIT_MAX_MS).contains(&value) {
        return Err(Failure::input("display timeout must be 1000–60000 ms"));
    }
    Ok(value)
}

pub(super) async fn after_set(
    client: &mut Client,
    response: &Value,
    timeout_ms: u64,
) -> Result<(), Failure> {
    let display = &response["display"];
    let wait = Wait {
        after: cursor(response)?,
        expected: Some(version_from(display)?),
        names: Vec::new(),
        timeout_ms,
    };
    let result = poll(client, &wait).await?;
    print(&result)
}

pub(super) async fn run(
    client: &mut Client,
    stream: bool,
    args: &[OsString],
) -> Result<(), Failure> {
    let (mut wait, after) = options(args, stream)?;
    let features = if stream {
        Some(client.call(Operation::Features, None, BUDGET).await?)
    } else {
        None
    };
    let list = client.call(Operation::List, None, BUDGET).await?;
    wait.after = after.unwrap_or(cursor(&list)?);
    let Some(features) = features else {
        return print(&poll(client, &wait).await?);
    };
    let start = print(&json!({
        "type": "display.ready", "pane_id": client.pane(), "cursor": wait.after,
        "epoch": list["epoch"], "features": features["features"], "renderers": features["renderers"],
    }));
    if broken_pipe(&start) {
        return Ok(());
    }
    start?;
    let interrupt = tokio::signal::ctrl_c();
    tokio::pin!(interrupt);
    let stream = tokio::select! { biased;
        signal = &mut interrupt => {
            signal.map_err(Failure::io)?;
            return print(&json!({"type": "display.end", "reason": "interrupted"}));
        }
        result = stream_events(client, wait) => result,
    };
    if broken_pipe(&stream) {
        return Ok(());
    }
    if let Err(error) = stream {
        print(&json!({"type": "display.end", "reason": error.message}))?;
        return Err(error);
    }
    Ok(())
}

fn options(args: &[OsString], stream: bool) -> Result<(Wait, Option<u64>), Failure> {
    let mut names = Vec::new();
    let mut after = None;
    let mut timeout_ms = None;
    let mut positional = false;
    let mut args = args.iter();
    while let Some(value) = args.next() {
        match utf8(value)? {
            "--" if !positional => positional = true,
            "--after" if !positional => {
                let next = args.next().ok_or_else(|| Failure::input(USAGE))?;
                if after.replace(unsigned(next)?).is_some() {
                    return Err(Failure::input("duplicate --after"));
                }
            }
            "--timeout-ms" if !stream && !positional => {
                let next = args.next().ok_or_else(|| Failure::input(USAGE))?;
                if timeout_ms.replace(wait_timeout(next)?).is_some() {
                    return Err(Failure::input("duplicate --timeout-ms"));
                }
            }
            name => {
                Name::parse(name).map_err(|error| Failure::input(error.to_string()))?;
                if (!positional && name.starts_with('-')) || names.iter().any(|other| other == name)
                {
                    return Err(Failure::input("invalid or repeated display name"));
                }
                names.push(name.to_owned());
            }
        }
    }
    if names.len() > if stream { WAIT_NAMES } else { 1 } {
        return Err(Failure::input("too many display names"));
    }
    Ok((
        Wait {
            after: 0,
            names,
            expected: None,
            timeout_ms: timeout_ms.unwrap_or(WAIT_DEFAULT_MS),
        },
        after,
    ))
}

fn cursor(result: &Value) -> Result<u64, Failure> {
    result["cursor"]
        .as_u64()
        .ok_or_else(|| failure("invalid display cursor"))
}

async fn poll(client: &mut Client, wait: &Wait) -> Result<Value, Failure> {
    let budget = Duration::from_millis(wait.timeout_ms) + BUDGET;
    let result = client
        .call(Operation::Wait, Some(&wait.encode()), budget)
        .await?;
    let changed = cursor(&result)?;
    let valid = match result["status"].as_str() {
        Some("event") => {
            result["event"].is_object()
                && changed > wait.after
                && cursor(&result["event"])? == changed
        }
        Some("timeout" | "overflow" | "changed") => {
            result["event"].is_null() && changed >= wait.after
        }
        _ => false,
    };
    if !valid || result["dropped"].as_u64().is_none() {
        return Err(failure("invalid display wait reply"));
    }
    Ok(result)
}

async fn stream_events(client: &mut Client, mut wait: Wait) -> Result<(), Failure> {
    let mut retry_since = None;
    loop {
        let result = match poll(client, &wait).await {
            Ok(result) => result,
            Err(error) if transient(&error) => {
                let started = retry_since.get_or_insert_with(Instant::now);
                if started.elapsed() >= RECONNECT {
                    return Err(error);
                }
                sleep(Duration::from_millis(150)).await;
                continue;
            }
            Err(error) => return Err(error),
        };
        retry_since = None;
        let next = cursor(&result)?;
        let dropped = result["dropped"]
            .as_u64()
            .ok_or_else(|| failure("invalid display wait reply"))?;
        if dropped > 0 {
            print(&json!({"type": "display.dropped", "count": dropped}))?;
        }
        if result["status"] == "event" {
            print(&result["event"])?;
        }
        wait.after = next;
    }
}

fn transient(error: &Failure) -> bool {
    matches!(
        error.message.as_str(),
        "display response unavailable"
            | "current pane socket is unavailable"
            | "display acknowledgement timed out"
    )
}

fn broken_pipe(result: &Result<(), Failure>) -> bool {
    result
        .as_ref()
        .err()
        .is_some_and(|error| error.name == "DisplayOutputClosed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_terminator_preserves_accepted_names_in_wait_and_events() {
        let args = ["--after", "7", "--timeout-ms", "1000", "--", "--all"].map(OsString::from);
        let (wait, after) = options(&args, false).unwrap();
        assert_eq!(wait.names, ["--all"]);
        assert_eq!(after, Some(7));
        assert_eq!(wait.timeout_ms, 1000);
        let args = ["--", "-foo", "--after", "--"].map(OsString::from);
        let (events, after) = options(&args, true).unwrap();
        assert_eq!(events.names, ["-foo", "--after", "--"]);
        assert_eq!(after, None);
    }
}
