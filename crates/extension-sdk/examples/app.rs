//! Declare main display `sdk-app` and optional views in the current Entry.
//! Semantic and visible increment actions use the same bounded counter/update.
use serde_json::{Value, json};
use sodashitsu_extension_sdk::{CallOptions, Client, Options, Session};
use uuid::Uuid;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone)]
struct Face {
    pane: String,
    name: String,
    instance: Uuid,
    kind: &'static str,
    current: Option<(Value, Value)>,
}
async fn rpc(client: &Client, method: &str, params: Value) -> Result<Value> {
    Ok(client
        .call(method, Some(params), CallOptions::default())
        .await?
        .ok_or("missing result")?)
}
fn identities(value: &Value, key: &str) -> Result<Vec<Face>> {
    let panes = value
        .as_array()
        .filter(|v| v.len() <= 64)
        .ok_or("invalid panes")?;
    let mut faces = Vec::new();
    for pane in panes {
        let id = pane["id"].as_str().ok_or("missing pane")?;
        Uuid::parse_str(id)?;
        let binding = &pane["content"]["binding"];
        if pane["content"]["kind"] == "app" && binding["extension_key"] == key {
            faces.push(Face {
                pane: id.into(),
                name: "sdk-app".into(),
                instance: Uuid::parse_str(binding["id"].as_str().ok_or("instance")?)?,
                kind: "panel",
                current: None,
            });
        }
        for view in pane["views"]
            .as_array()
            .filter(|v| v.len() <= 8)
            .ok_or("invalid views")?
        {
            if view["extension_key"] != key {
                continue;
            }
            let instance = Uuid::parse_str(view["id"].as_str().ok_or("view id")?)?;
            let kind = if matches!(view["placement"].as_str(), Some("band-top" | "band-bottom")) {
                "band"
            } else {
                "panel"
            };
            faces.push(Face {
                pane: id.into(),
                name: instance.simple().to_string(),
                instance,
                kind,
                current: None,
            });
        }
    }
    if faces.len() > 128 {
        return Err("face budget".into());
    }
    Ok(faces)
}
fn increment(count: &mut u64, params: &Value) -> Result<Value> {
    let object = params.as_object().ok_or("object required")?;
    if object.keys().any(|key| key != "amount") {
        return Err("unknown input".into());
    }
    let amount = match object.get("amount") {
        None => 1,
        Some(v) => v.as_u64().ok_or("unsigned amount required")?,
    };
    *count = count.checked_add(amount).ok_or("counter limit")?;
    Ok(json!({"count":*count,"max":u64::MAX}))
}
async fn refresh(client: &Client, faces: &mut [Face], count: u64) -> Result<()> {
    for face in faces {
        let content = if face.kind == "band" {
            format!("SDK app count {count}")
        } else {
            format!(
                "<p>SDK app count {count}</p><button data-soda-action=\"increment\">増やす</button>"
            )
        };
        let result=rpc(client,"display.set",json!({"paneId":face.pane,"name":face.name,"kind":face.kind,"format":if face.kind=="band"{"text"}else{"html"},"title":"SDK app","content":content})).await?;
        face.current = Some((
            result["display"]["id"].clone(),
            result["display"]["version"].clone(),
        ));
    }
    Ok(())
}
async fn run() -> Result<()> {
    let enable_notices = std::env::args().any(|a| a == "--enable-notices");
    let mut session = Session::stdio(Options::default()).await?;
    let run = session.hello().run_id();
    let client = session.client();
    let mut ops = vec![
        json!({"name":"increment","description":"カウンターを増やす","input_schema":{"type":"object","properties":{"amount":{"type":"integer","minimum":0}},"additionalProperties":false}}),
        json!({"name":"echo","description":"入力をそのまま返す","input_schema":{"type":"object"}}),
    ];
    if enable_notices {
        ops.push(json!({"name":"notify","description":"拡張通知を発行する","input_schema":{"type":"object"}}));
        ops.push(json!({"name":"revoke_notice","description":"拡張通知を失効する","input_schema":{"type":"object"}}));
    }
    let registered = rpc(&client, "app.register", json!({"operations": ops})).await?;
    let key = registered["key"].as_str().ok_or("missing key")?.to_owned();
    let version = registered["version"]
        .as_str()
        .ok_or("missing version")?
        .to_owned();
    let panes = client
        .call("ext.panes", None, CallOptions::default())
        .await?
        .ok_or("missing panes")?;
    let mut faces = identities(&panes, &key)?;
    let mut count = 0u64;
    refresh(&client, &mut faces, count).await?;
    // Per-instance identity is taken from current ext.panes, never invented.
    while let Some(event) = session.next_event().await? {
        if event.kind() == "ext.panes" {
            faces = identities(&event.value()["panes"], &key)?;
            refresh(&client, &mut faces, count).await?;
            continue;
        }
        if let Some(call) = event.app_call()? {
            let target = call.target();
            let current = target.run_id().as_uuid() == run
                && target.extension_key().as_str() == key
                && target.registration_version().to_string() == version
                && faces.iter().any(|f| {
                    f.instance == target.instance_id().as_uuid()
                        && f.pane == target.pane_id().to_string()
                });
            let result = if !current {
                Err("stale target".into())
            } else {
                match call.operation().as_str() {
                    "increment" => increment(&mut count, call.params()),
                    "echo" => Ok(call.params().clone()),
                    "notify" if enable_notices => {
                        rpc(&client, "notice.publish", call.params().clone()).await
                    }
                    "revoke_notice" if enable_notices => {
                        rpc(&client, "notice.revoke", call.params().clone()).await
                    }
                    _ => Err("unknown operation".into()),
                }
            };
            let result = match result {
                Ok(value) => match refresh(&client, &mut faces, count).await {
                    Ok(()) => Ok(value),
                    Err(_) => Err("display update failed after operation".into()),
                },
                Err(error) => Err(error),
            };
            let params = match result {
                Ok(value) => json!({"call_id":call.call_id(),"ok":true,"result":value}),
                Err(_) => {
                    json!({"call_id":call.call_id(),"ok":false,"error":"operation rejected or display update incomplete"})
                }
            };
            rpc(&client, "app.result", params).await?;
            continue;
        }
        if event.kind() == "display.action" {
            let value = event.value();
            if value["action"] == "increment"
                && faces.iter().any(|f| {
                    value["paneId"] == f.pane
                        && value["name"] == f.name
                        && f.current.as_ref().is_some_and(|(id, version)| {
                            value["displayId"] == *id && value["version"] == *version
                        })
                })
            {
                increment(&mut count, &json!({}))?;
                refresh(&client, &mut faces, count).await?;
            }
        }
    }
    if !session.closed().await.transport_closed {
        return Err("incomplete close".into());
    }
    Ok(())
}
#[tokio::main(flavor = "current_thread")]
async fn main() {
    if run().await.is_err() {
        eprintln!("Rust SDK app example failed");
        std::process::exit(1);
    }
}
