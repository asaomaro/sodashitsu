//! Run as an approved extension bound to an app; arguments are the registered key,
//! the relative instruction path, and the local receipt file.
use serde_json::Value;
use sodashitsu_extension_sdk::{
    CallOptions, Options, Session,
    task::{Id, OperatorEngine, OperatorRequest, OperatorRequestRef, RelativePath, Target},
};
use std::{env, fs, path::Path};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<_> = env::args().skip(1).collect();
    let [key, file, receipt] = arguments.as_slice() else {
        return Err("expected registered key, relative instruction path and receipt file".into());
    };
    let file = RelativePath::parse(file)?;
    let receipt = Path::new(receipt);
    if !receipt.is_absolute() {
        return Err("receipt file must have an absolute path".into());
    }
    let mut session = Session::stdio(Options::default()).await?;
    let client = session.client();
    let options = CallOptions::default();
    let panes = client
        .call("ext.panes", None, options.clone())
        .await?
        .ok_or("missing pane list")?;
    let mut receipts = Vec::new();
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
        let current = client
            .task_operator_status(
                &OperatorRequestRef {
                    request_id: note.request_id,
                },
                options.clone(),
            )
            .await?;
        receipts.push(current.to_value());
    }
    let temporary = receipt.with_extension("pending");
    fs::write(&temporary, serde_json::to_vec(&receipts)?)?;
    fs::rename(temporary, receipt)?;
    while session.next_event().await?.is_some() {}
    Ok(())
}
