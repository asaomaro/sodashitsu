//! Current display example. stdout is reserved for SDK NDJSON; no host credentials.
use serde_json::{Value, json};
use sodashitsu_extension_sdk::{CallOptions, Client, Options, Session};

const PANEL: &str = "sdk-panel";
const BAND: &str = "sdk-band";
const SCRIPT: &str = "sdk-script";
const SCRIPT_BODY: &str = r#"<p>Rust SDK data: <span id="data">待機中</span></p><label>Script input<input id="input"></label><button onclick="soda.action('ping')">更新を要求</button><script>
window.addEventListener('message',event=>{const value=event.data;document.getElementById('data').textContent=String(value.count)+' / '+String(value.max)+' / '+typeof value.max;});
soda.action('script-ready');
</script>"#;
async fn call(
    client: &Client,
    method: &str,
    params: Value,
) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(client
        .call(method, Some(params), CallOptions::default())
        .await?
        .ok_or("missing current result")?)
}
async fn refresh(
    client: &Client,
    pane: &str,
    count: u64,
    script_disabled: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut body = format!(
        "<p>Rust SDK count {count}</p><button data-soda-action=\"increment\">増やす</button><button data-soda-action=\"script\">スクリプトを開く</button><button data-soda-action=\"close\">すべて閉じる</button>"
    );
    if script_disabled {
        body.push_str("<p>スクリプト表示は許可されていません</p>");
    }
    call(client,"display.set",json!({"paneId":pane,"name":PANEL,"kind":"panel","dock":"left","format":"html","title":"Rust SDK status","content":body})).await?;
    call(client,"display.set",json!({"paneId":pane,"name":BAND,"kind":"band","edge":"bottom","format":"text","title":"Rust SDK progress","size":32,"content":format!("Rust SDK: {count}")})).await?;
    Ok(())
}
async fn send(client: &Client, pane: &str, count: u64) -> Result<(), Box<dyn std::error::Error>> {
    let result = call(
        client,
        "display.send",
        json!({"paneId":pane,"name":SCRIPT,"data":{"count":count,"max":u64::MAX}}),
    )
    .await?;
    // queued is a renderer handoff count, not evidence of author execution.
    eprintln!(
        "{}",
        json!({"event":"display-send","queued":result["queued"]})
    );
    Ok(())
}
fn first_pane(panes: &Value) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let panes = panes.as_array().ok_or("invalid pane result")?;
    let Some(first) = panes.first() else {
        return Ok(None);
    };
    Ok(Some(
        first
            .get("id")
            .and_then(Value::as_str)
            .ok_or("missing pane id")?
            .to_owned(),
    ))
}
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut session = Session::stdio(Options::default()).await?;
    let client = session.client();
    let script_allowed = session
        .hello()
        .allow()
        .iter()
        .any(|allow| allow == "script-html");
    let panes = client
        .call("ext.panes", None, CallOptions::default())
        .await?
        .ok_or("missing current result")?;
    let mut pane = first_pane(&panes)?;
    let mut count = 0u64;
    let mut script_target: Option<(Value, Value)> = None;
    if let Some(pane) = &pane {
        refresh(&client, pane, count, false).await?;
    }
    eprintln!(
        "{}",
        json!({"event":"display-example-ready","kind":"rust-sdk"})
    );
    while let Some(event) = session.next_event().await? {
        let value = event.value();
        if event.kind() == "ext.panes" {
            let panes = &value["panes"];
            let still_present = pane.as_ref().is_some_and(|id| {
                panes.as_array().is_some_and(|values| {
                    values.iter().any(|value| value["id"].as_str() == Some(id))
                })
            });
            if !still_present {
                pane = first_pane(panes)?;
                count = 0;
                script_target = None;
                if let Some(pane) = &pane {
                    refresh(&client, pane, count, false).await?;
                }
            }
            continue;
        }
        if event.kind() == "display.closed" {
            if value["name"] == SCRIPT
                && script_target.as_ref().is_some_and(|(id, version)| {
                    value["displayId"] == *id && value["version"] == *version
                })
            {
                script_target = None;
            }
            continue;
        }
        if event.kind() != "display.action" || value["paneId"].as_str() != pane.as_deref() {
            continue;
        }
        let Some(pane) = pane.as_deref() else {
            continue;
        };
        match (value["name"].as_str(), value["action"].as_str()) {
            (Some(PANEL), Some("increment")) | (Some(SCRIPT), Some("ping")) => {
                count = count.checked_add(1).ok_or("counter limit")?;
                refresh(&client, pane, count, false).await?;
                if script_target.is_some() {
                    send(&client, pane, count).await?;
                }
            }
            (Some(PANEL), Some("script")) => {
                let features = client
                    .call("display.features", None, CallOptions::default())
                    .await?
                    .ok_or("missing current result")?;
                if script_allowed && features["scriptEnabled"] == true {
                    let result=call(&client,"display.set",json!({"paneId":pane,"name":SCRIPT,"kind":"panel","dock":"right","format":"script-html","title":"Rust SDK script","content":SCRIPT_BODY})).await?;
                    script_target = Some((
                        result["display"]["id"].clone(),
                        result["display"]["version"].clone(),
                    ));
                } else {
                    refresh(&client, pane, count, true).await?;
                    eprintln!("{}", json!({"event":"display-script-not-enabled"}));
                }
            }
            (Some(SCRIPT), Some("script-ready")) => {
                if script_target.is_some() {
                    send(&client, pane, count).await?;
                }
            }
            (Some(PANEL), Some("close")) => {
                call(&client, "display.close", json!({"paneId":pane,"all":true})).await?;
                script_target = None;
            }
            _ => {}
        }
    }
    if !session.closed().await.transport_closed {
        return Err("incomplete SDK close".into());
    }
    Ok(())
}
#[tokio::main(flavor = "current_thread")]
async fn main() {
    if run().await.is_err() {
        eprintln!("Rust SDK display example failed");
        std::process::exit(1);
    }
}
