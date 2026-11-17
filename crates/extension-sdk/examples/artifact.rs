//! Current Entry: sdk-artifact main display or a non-band view, requires_project:true.
#[cfg(target_os = "linux")]
mod linux {
    use serde_json::{Value, json};
    use sodashitsu_extension_sdk::{
        CallOptions, Client, ErrorKind, Options, Session,
        artifact::{Open, Reference, stamp},
    };
    use uuid::Uuid;
    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
    const BODY: &str = include_str!("../../../packages/extension-sdk/examples/artifact.html");
    struct Face {
        pane: String,
        instance: String,
        project: String,
        name: String,
        current: Option<(Value, Value)>,
    }
    fn select(panes: &Value, key: &str) -> Result<Option<Face>> {
        for pane in panes.as_array().filter(|p| p.len() <= 64).ok_or("panes")? {
            let Some(project) = pane["project_dir"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            let id = pane["id"].as_str().ok_or("pane")?;
            let candidate = |instance: &str, name: String| -> Result<Face> {
                Uuid::parse_str(id)?;
                Uuid::parse_str(instance)?;
                Ok(Face {
                    pane: id.into(),
                    instance: instance.into(),
                    project: project.into(),
                    name,
                    current: None,
                })
            };
            if pane["content"]["kind"] == "app"
                && pane["content"]["binding"]["extension_key"] == key
            {
                return candidate(
                    pane["content"]["binding"]["id"]
                        .as_str()
                        .ok_or("instance")?,
                    "sdk-artifact".into(),
                )
                .map(Some);
            }
            for view in pane["views"]
                .as_array()
                .filter(|v| v.len() <= 8)
                .ok_or("views")?
            {
                if view["extension_key"] == key
                    && !matches!(view["placement"].as_str(), Some("band-top" | "band-bottom"))
                {
                    let instance = view["id"].as_str().ok_or("view")?;
                    return candidate(instance, Uuid::parse_str(instance)?.simple().to_string())
                        .map(Some);
                }
            }
        }
        Ok(None)
    }
    async fn rpc(client: &Client, method: &str, value: Value) -> Result<Value> {
        Ok(client
            .call(method, Some(value), CallOptions::default())
            .await?
            .ok_or("result")?)
    }
    async fn release(client: &Client, reference: &mut Option<Reference>) -> bool {
        match reference.take() {
            Some(old) => client
                .artifact_close(&old, CallOptions::default())
                .await
                .is_ok(),
            None => true,
        }
    }
    async fn refresh(
        client: &Client,
        face: &mut Option<Face>,
        reference: &mut Option<Reference>,
        panes: &Value,
        key: &str,
    ) -> Result<()> {
        let next = select(panes, key)?;
        if face.as_ref().zip(next.as_ref()).is_some_and(|(a, b)| {
            a.pane == b.pane
                && a.instance == b.instance
                && a.project == b.project
                && a.name == b.name
        }) {
            return Ok(());
        }
        release(client, reference).await;
        *face = next;
        if let Some(face) = face {
            let result=rpc(client,"display.set",json!({"paneId":face.pane,"name":face.name,"kind":"panel","format":"script-html","title":"成果物","content":BODY})).await?;
            face.current = Some((
                result["display"]["id"].clone(),
                result["display"]["version"].clone(),
            ));
        }
        Ok(())
    }
    pub async fn run() -> Result<()> {
        let mut session = Session::stdio(Options::default()).await?;
        let client = session.client();
        let registered=rpc(&client,"app.register",json!({"operations":[{"name":"status","description":"成果物の表示状態","input_schema":{"type":"object","properties":{},"additionalProperties":false}}]})).await?;
        let key = registered["key"].as_str().ok_or("key")?;
        let mut face = None;
        let mut reference = None;
        let panes = client
            .call("ext.panes", None, CallOptions::default())
            .await?
            .ok_or("panes")?;
        refresh(&client, &mut face, &mut reference, &panes, key).await?;
        while let Some(event) = session.next_event().await? {
            let v = event.value();
            if event.kind() == "ext.panes" {
                refresh(&client, &mut face, &mut reference, &v["panes"], key).await?;
                continue;
            }
            if let Some(call) = event.app_call()? {
                let t = call.target();
                let valid = face.as_ref().is_some_and(|f| {
                    t.run_id().as_uuid() == session.hello().run_id()
                        && t.extension_key().as_str() == key
                        && Some(t.registration_version().to_string().as_str())
                            == registered["version"].as_str()
                        && t.pane_id().to_string() == f.pane
                        && t.instance_id().to_string() == f.instance
                }) && call.operation().as_str() == "status"
                    && call.params().as_object().is_some_and(|p| p.is_empty());
                let reply = if valid {
                    json!({"call_id":call.call_id(),"ok":true,"result":{"open":reference.is_some()}})
                } else {
                    json!({"call_id":call.call_id(),"ok":false,"error":"current target required"})
                };
                rpc(&client, "app.result", reply).await?;
                continue;
            }
            let Some(f) = face.as_ref() else { continue };
            if v["paneId"] != f.pane
                || v["name"] != f.name
                || !f
                    .current
                    .as_ref()
                    .is_some_and(|(id, version)| v["displayId"] == *id && v["version"] == *version)
            {
                continue;
            }
            if event.kind() == "display.closed" {
                release(&client, &mut reference).await;
                face = None;
                continue;
            }
            if event.kind() != "display.action"
                || !matches!(v["action"].as_str(), Some("open" | "close"))
            {
                continue;
            }
            let Some(nonce) = v["data"]["nonce"].as_str().filter(|s| {
                s.len() == 32
                    && s.bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            }) else {
                continue;
            };
            let Some(epoch) = v["data"]["epoch"].as_str().filter(|s| {
                !s.is_empty()
                    && s.len() <= 16
                    && !s.starts_with('0')
                    && s.bytes().all(|b| b.is_ascii_digit())
            }) else {
                continue;
            };
            let closed = release(&client, &mut reference).await;
            let data = if !closed {
                json!({"nonce":nonce,"epoch":epoch,"status":"unknown"})
            } else if v["action"] == "close" {
                continue;
            } else {
                let selection = (|| -> Result<Open> {
                    let metadata =
                        std::fs::metadata(std::path::Path::new(&f.project).join("report.html"))?;
                    Ok(Open::from_value(
                        json!({"pane_id":f.pane,"instance_id":f.instance,"path":"report.html","kind":"html","stamp":stamp(&metadata)?}),
                    )?)
                })();
                match selection {
                    Ok(open) => match client.artifact_open(&open, CallOptions::default()).await {
                        Ok(known) => {
                            let data = json!({"nonce":nonce,"epoch":epoch,"status":"opened","path":known.path()});
                            reference = Some(known);
                            data
                        }
                        Err(error) => {
                            json!({"nonce":nonce,"epoch":epoch,"status":if error.kind()==ErrorKind::OutcomeUnknown{"unknown"}else{"error"}})
                        }
                    },
                    Err(_) => json!({"nonce":nonce,"epoch":epoch,"status":"error"}),
                }
            };
            // The script checks its own nonce/epoch before mounting; no focus calls.
            if rpc(
                &client,
                "display.send",
                json!({"paneId":f.pane,"name":f.name,"data":data}),
            )
            .await
            .is_err()
            {
                release(&client, &mut reference).await;
            }
        }
        release(&client, &mut reference).await;
        if !session.closed().await.transport_closed {
            return Err("incomplete close".into());
        }
        Ok(())
    }
}
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    if linux::run().await.is_err() {
        eprintln!("Rust SDK artifact example failed");
        std::process::exit(1)
    }
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Artifact example requires the Linux backend");
    std::process::exit(1)
}
