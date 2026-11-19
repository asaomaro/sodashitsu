//! Run as an approved extension bound to an app; arguments are the registered key,
//! the relative instruction path, and the local receipt file. Optionally pass a
//! query trigger and a status file to read the same requests again on demand.
use serde_json::Value;
use sodashitsu_extension_sdk::{
    CallOptions, Options, Session,
    task::{Id, OperatorEngine, OperatorRequest, OperatorRequestRef, RelativePath, Target},
};
use std::{
    env, fs,
    io::{ErrorKind, Read},
    path::Path,
    time::Duration,
};

fn publish(path: &Path, rows: &[Value]) -> Result<(), Box<dyn std::error::Error>> {
    let temporary = path.with_extension("pending");
    fs::write(&temporary, serde_json::to_vec(rows)?)?;
    fs::rename(temporary, path)?;
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<_> = env::args().skip(1).collect();
    let (key, file, receipt, query) =
        match arguments.as_slice() {
            [key, file, receipt] => (key, file, receipt, None),
            [key, file, receipt, trigger, status] => (
                key,
                file,
                receipt,
                Some((Path::new(trigger), Path::new(status))),
            ),
            _ => return Err(
                "expected a key, instruction and receipt with an optional query and status path"
                    .into(),
            ),
        };
    let file = RelativePath::parse(file)?;
    let receipt = Path::new(receipt);
    if !receipt.is_absolute()
        || query.is_some_and(|(trigger, status)| !trigger.is_absolute() || !status.is_absolute())
    {
        return Err("receipt, trigger and status files must have absolute paths".into());
    }
    let mut session = Session::stdio(Options::default()).await?;
    let client = session.client();
    let options = CallOptions::default();
    let panes = client
        .call("ext.panes", None, options.clone())
        .await?
        .ok_or("missing pane list")?;
    let mut receipts = Vec::new();
    let mut references = Vec::new();
    for pane in panes
        .as_array()
        .filter(|panes| panes.len() <= 64)
        .ok_or("invalid pane list")?
    {
        if pane["content"]["kind"] != "app"
            || pane["content"]["binding"]["extension_key"] != key.as_str()
        {
            continue;
        }
        let operand = |field: &Value| -> Result<Id, Box<dyn std::error::Error>> {
            Ok(Id::parse(field.as_str().ok_or("missing application ID")?)?)
        };
        let request = OperatorRequest::new(
            Target::new(
                operand(&pane["id"])?,
                operand(&pane["content"]["binding"]["id"])?,
            ),
            OperatorEngine::Codex,
            file.clone(),
        )?;
        let note = client
            .task_operator_request(&request, options.clone())
            .await?;
        let reference = OperatorRequestRef {
            request_id: note.request_id,
        };
        let current = client
            .task_operator_status(&reference, options.clone())
            .await?;
        receipts.push(current.to_value());
        references.push(reference);
    }
    publish(receipt, &receipts)?;
    if let Some((trigger, status)) = query {
        let mut tick = tokio::time::interval(Duration::from_millis(150));
        loop {
            tokio::select! {
                event = session.next_event() => if event?.is_none() { break; },
                _ = tick.tick() => {
                    let file = match fs::File::open(trigger) {
                        Ok(file) => file,
                        Err(error) if error.kind() == ErrorKind::NotFound => continue,
                        Err(error) => return Err(error.into()),
                    };
                    let mut selected = String::new();
                    file.take(37).read_to_string(&mut selected)?;
                    fs::remove_file(trigger)?;
                    let explicit = if selected.is_empty() {
                        None
                    } else {
                        Some([OperatorRequestRef { request_id: Id::parse(&selected)? }])
                    };
                    let mut results = Vec::new();
                    let queries = explicit.as_ref().map_or(references.as_slice(), |one| &one[..]);
                    for reference in queries {
                        let result = match client.task_operator_status(reference, options.clone()).await {
                            Ok(result) => result.to_value(),
                            Err(error) if error.service().is_some_and(|service| service.code() == "task_not_found") => {
                                serde_json::json!({"request_id": reference.request_id, "error": "task_not_found"})
                            }
                            Err(error) => return Err(error.into()),
                        };
                        results.push(result);
                    }
                    publish(status, &results)?;
                }
            }
        }
    } else {
        while session.next_event().await?.is_some() {}
    }
    Ok(())
}
