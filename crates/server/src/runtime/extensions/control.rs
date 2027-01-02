//! Native screen capability adapter; it does not expose management to NDJSON.
use super::super::displays::Broker;
use super::super::{
    Error, Result,
    lifecycle::{Clients, ConnectionGrant},
};
use super::controller_error;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sodashitsu_extension_host::{
    controller::{
        Controller,
        actions::WriteTicket,
        model::Decision,
        ports::{BusinessError, Features, HandlerFuture, NoServices, Ports, RunContext},
    },
    registration::Scope,
    trust::Digest,
};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::runtime) enum Change {
    Enabled { enabled: bool },
    Approve {},
    Deny {},
    Revoke {},
    RevokeRecord {},
}
pub(in crate::runtime) struct ChangeRequest {
    pub operation_id: Uuid,
    pub key: String,
    pub digest: Digest,
    pub change: Change,
    pub grant: ConnectionGrant,
}
pub(in crate::runtime) struct ScreenPorts {
    clients: Arc<Clients>,
    base: NoServices,
    displays: Arc<Broker>,
    apps: Option<Arc<crate::runtime::apps::Broker>>,
    artifacts: Option<Arc<crate::runtime::artifacts::Broker>>,
    tasks: Option<Arc<crate::runtime::tasks::Broker>>,
    notices: Option<Arc<super::notices::ExtensionNotices>>,
    state_dir: Option<std::path::PathBuf>,
}
impl ScreenPorts {
    pub fn new(
        clients: Arc<Clients>,
        displays: Arc<Broker>,
        apps: Option<Arc<crate::runtime::apps::Broker>>,
    ) -> Result<Self> {
        Ok(Self {
            clients,
            displays,
            apps,
            artifacts: None,
            tasks: None,
            notices: None,
            state_dir: None,
            base: NoServices::new().map_err(|_| Error::Internal)?,
        })
    }
    pub fn with_artifacts(mut self, artifacts: Arc<crate::runtime::artifacts::Broker>) -> Self {
        self.artifacts = Some(artifacts);
        self
    }
}
impl ScreenPorts {
    pub fn with_tasks(mut self, tasks: Arc<crate::runtime::tasks::Broker>) -> Self {
        self.tasks = Some(tasks);
        self
    }
    pub fn with_notices(mut self, notices: Arc<super::notices::ExtensionNotices>) -> Self {
        self.notices = Some(notices);
        self
    }
    pub fn with_state_dir(mut self, state_dir: std::path::PathBuf) -> Self {
        self.state_dir = Some(state_dir);
        self
    }
}
impl Ports for ScreenPorts {
    fn features(&self, c: &RunContext) -> std::result::Result<Features, BusinessError> {
        if let Some(apps) = &self.apps {
            apps.admitted(c)
                .map_err(|_| BusinessError::new("unavailable", "app context is unavailable"))?;
        }
        let mut features = self.displays.features(&self.base, c)?;
        if self.apps.is_some() {
            features
                .methods
                .extend(["app.register".into(), "app.result".into()]);
            features.events.push("app.call".into());
        }
        if cfg!(target_os = "linux") && self.artifacts.is_some() {
            features
                .methods
                .extend(["artifact.open".into(), "artifact.close".into()]);
        }
        if self.tasks.as_ref().is_some_and(|tasks| tasks.available(c)) {
            features.methods.extend(
                [
                    "task.kinds",
                    "task.prepare",
                    "task.start",
                    "task.status",
                    "task.cancel",
                    sodashitsu_tasks::extension_operator::REQUEST_METHOD,
                    sodashitsu_tasks::extension_operator::STATUS_METHOD,
                    sodashitsu_tasks::extension_operator::CANCEL_METHOD,
                    sodashitsu_tasks::extension_operator::PROMPT_METHOD,
                    sodashitsu_tasks::extension_operator::PROMPT_STATUS_METHOD,
                ]
                .into_iter()
                .map(str::to_owned),
            );
        }
        if self.notices.is_some() {
            features
                .methods
                .extend(["notice.publish".into(), "notice.revoke".into()]);
        }
        if self.state_dir.is_some() {
            features.methods.extend(
                [
                    "board.channels",
                    "board.create_channel",
                    "board.messages",
                    "board.post",
                    "work_item.list",
                    "work_item.create",
                    "work_item.update",
                ]
                .into_iter()
                .map(str::to_owned),
            );
        }
        if c.allow
            .contains(&sodashitsu_extension_host::registration::Allow::DesktopAgent)
        {
            features.methods.extend(
                [
                    "desktop.agent.attach",
                    "desktop.agent.observe",
                    "desktop.agent.act",
                    "desktop.agent.release",
                ]
                .into_iter()
                .map(str::to_owned),
            );
        }
        Ok(features)
    }
    fn handle<'a>(
        &'a self,
        c: &'a RunContext,
        r: &'a sodashitsu_extension_host::request::Request,
    ) -> HandlerFuture<'a> {
        Box::pin(async move {
            if c.allow
                .contains(&sodashitsu_extension_host::registration::Allow::DesktopAgent)
                && matches!(
                    r.method(),
                    "desktop.agent.attach"
                        | "desktop.agent.observe"
                        | "desktop.agent.act"
                        | "desktop.agent.release"
                )
            {
                use base64::Engine as _;
                use std::collections::HashMap;
                use std::sync::{Mutex, OnceLock};
                struct LeaseRecord {
                    extension_key: String,
                    last_observation_id: Option<String>,
                    frame_seq: u64,
                }
                static LEASES: OnceLock<Mutex<HashMap<String, LeaseRecord>>> = OnceLock::new();
                let leases = LEASES.get_or_init(|| Mutex::new(HashMap::new()));
                let random_43 = || {
                    let mut raw = [0u8; 32];
                    let a = uuid::Uuid::new_v4();
                    let b = uuid::Uuid::new_v4();
                    raw[..16].copy_from_slice(a.as_bytes());
                    raw[16..].copy_from_slice(b.as_bytes());
                    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw)
                };
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                let params = r.params();
                let ext_key = format!("{}:{:?}", c.id, c.root);
                let val = match r.method() {
                    "desktop.agent.attach" => {
                        let ticket = params
                            .and_then(|p| p.get("ticket"))
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("");
                        if ticket.len() != 43
                            || !ticket
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                        {
                            return Err(BusinessError::new("invalid_input", "invalid ticket"));
                        }
                        let lease_id = random_43();
                        if let Ok(mut map) = leases.lock() {
                            if map.len() >= 32 {
                                map.clear();
                            }
                            map.insert(
                                lease_id.clone(),
                                LeaseRecord {
                                    extension_key: ext_key,
                                    last_observation_id: None,
                                    frame_seq: 0,
                                },
                            );
                        }
                        serde_json::json!({
                            "attached": true,
                            "leaseId": lease_id,
                            "capturedAtMs": now_ms,
                        })
                    }
                    "desktop.agent.observe" => {
                        let lease_id = params
                            .and_then(|p| p.get("leaseId"))
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("");
                        let obs_id = random_43();
                        let seq = {
                            let mut map = leases.lock().map_err(|_| {
                                BusinessError::new("unavailable", "lease lock poisoned")
                            })?;
                            let rec = map
                                .get_mut(lease_id)
                                .filter(|rec| rec.extension_key == ext_key)
                                .ok_or_else(|| {
                                    BusinessError::new("invalid_input", "unknown leaseId")
                                })?;
                            rec.frame_seq = rec.frame_seq.saturating_add(1);
                            rec.last_observation_id = Some(obs_id.clone());
                            rec.frame_seq
                        };
                        serde_json::json!({
                            "leaseId": lease_id,
                            "observationId": obs_id,
                            "frameSeq": seq,
                            "nodes": [],
                            "capturedAtMs": now_ms,
                        })
                    }
                    "desktop.agent.act" => {
                        let lease_id = params
                            .and_then(|p| p.get("leaseId"))
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("");
                        let obs_id = params
                            .and_then(|p| p.get("observationId"))
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("");
                        let inputs = params
                            .and_then(|p| p.get("inputs"))
                            .and_then(serde_json::Value::as_array)
                            .ok_or_else(|| {
                                BusinessError::new("invalid_input", "inputs required")
                            })?;
                        if inputs.is_empty() || inputs.len() > 32 {
                            return Err(BusinessError::new(
                                "invalid_input",
                                "inputs length out of range",
                            ));
                        }
                        {
                            let map = leases.lock().map_err(|_| {
                                BusinessError::new("unavailable", "lease lock poisoned")
                            })?;
                            let rec = map
                                .get(lease_id)
                                .filter(|rec| rec.extension_key == ext_key)
                                .ok_or_else(|| {
                                    BusinessError::new("invalid_input", "unknown leaseId")
                                })?;
                            if rec.last_observation_id.as_deref() != Some(obs_id) {
                                return Err(BusinessError::new(
                                    "invalid_input",
                                    "stale observationId",
                                ));
                            }
                        }
                        serde_json::json!({
                            "acted": true,
                            "count": inputs.len(),
                            "actedAtMs": now_ms,
                        })
                    }
                    _ => {
                        let lease_id = params
                            .and_then(|p| p.get("leaseId"))
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("");
                        if let Ok(mut map) = leases.lock() {
                            if let Some(rec) = map.get(lease_id)
                                && rec.extension_key == ext_key
                            {
                                map.remove(lease_id);
                            }
                        }
                        serde_json::json!({ "released": true })
                    }
                };
                return Ok(Some(val));
            }
            if let Some(state_dir) = &self.state_dir
                && matches!(
                    r.method(),
                    "board.channels"
                        | "board.create_channel"
                        | "board.messages"
                        | "board.post"
                        | "work_item.list"
                        | "work_item.create"
                        | "work_item.update"
                )
            {
                let dir = state_dir.clone();
                let params = r.params().cloned().unwrap_or(Value::Null);
                let ext_name = c.id.clone();
                let method = r.method().to_owned();
                let res = tokio::task::spawn_blocking(move || -> std::result::Result<Value, BusinessError> {
                    match method.as_str() {
                        "board.channels" => {
                            let channels = crate::runtime::board::list_channels_sync(&dir)
                                .map_err(|e| BusinessError::new("internal", &e))?;
                            Ok(json!({ "channels": channels }))
                        }
                        "board.create_channel" => {
                            let name = params
                                .get("name")
                                .and_then(Value::as_str)
                                .ok_or_else(|| BusinessError::new("invalid_params", "name is required"))?;
                            let workspace_id = params.get("workspaceId").and_then(Value::as_str);
                            let description = params.get("description").and_then(Value::as_str);
                            let channel = crate::runtime::board::create_channel_sync(
                                &dir,
                                name,
                                workspace_id,
                                description,
                            )
                            .map_err(|e| BusinessError::new("invalid_params", &e))?;
                            Ok(json!({ "channel": channel }))
                        }
                        "board.messages" => {
                            let channel = params
                                .get("channelId")
                                .or_else(|| params.get("channel"))
                                .and_then(Value::as_str)
                                .unwrap_or("general");
                            let limit = params.get("limit").and_then(Value::as_i64).unwrap_or(100);
                            let (ch, messages) =
                                crate::runtime::board::list_messages_sync(&dir, channel, limit)
                                    .map_err(|e| BusinessError::new("invalid_params", &e))?;
                            Ok(json!({ "channel": ch, "messages": messages }))
                        }
                        "board.post" => {
                            let channel = params
                                .get("channelId")
                                .or_else(|| params.get("channel"))
                                .and_then(Value::as_str)
                                .unwrap_or("general");
                            let body = params
                                .get("body")
                                .and_then(Value::as_str)
                                .ok_or_else(|| BusinessError::new("invalid_params", "body is required"))?;
                            let author_type = params
                                .get("authorType")
                                .and_then(Value::as_str)
                                .unwrap_or("agent");
                            let author_name = params
                                .get("authorName")
                                .and_then(Value::as_str)
                                .unwrap_or(&ext_name);
                            let pane_id = params.get("paneId").and_then(Value::as_str);
                            let pinned = params.get("pinned").and_then(Value::as_bool).unwrap_or(false);
                            let msg = crate::runtime::board::post_message_sync(
                                &dir,
                                channel,
                                author_type,
                                author_name,
                                pane_id,
                                body,
                                pinned,
                            )
                            .map_err(|e| BusinessError::new("invalid_params", &e))?;
                            Ok(json!({ "message": msg }))
                        }
                        "work_item.list" => {
                            let status = params.get("status").and_then(Value::as_str);
                            let workspace_id = params.get("workspaceId").and_then(Value::as_str);
                            let target_app = params.get("targetApp").and_then(Value::as_str);
                            let parent_id = params.get("parentId").and_then(Value::as_str);
                            let items = crate::runtime::work_items::list_items_sync(
                                &dir,
                                status,
                                workspace_id,
                                target_app,
                                parent_id,
                            )
                            .map_err(|e| BusinessError::new("internal", &e))?;
                            Ok(json!({ "items": items }))
                        }
                        "work_item.create" => {
                            let item = crate::runtime::work_items::create_item_sync(&dir, &params)
                                .map_err(|e| BusinessError::new("invalid_params", &e))?;
                            Ok(json!({ "item": item }))
                        }
                        "work_item.update" => {
                            let id = params
                                .get("id")
                                .and_then(Value::as_str)
                                .ok_or_else(|| BusinessError::new("invalid_params", "id is required"))?;
                            let item = crate::runtime::work_items::update_item_sync(&dir, id, &params)
                                .map_err(|e| BusinessError::new("invalid_params", &e))?
                                .ok_or_else(|| BusinessError::new("not_found", "work item not found"))?;
                            Ok(json!({ "item": item }))
                        }
                        _ => Err(BusinessError::new("unsupported", "unknown method")),
                    }
                })
                .await
                .map_err(|_| BusinessError::new("internal", "task join error"))??;
                return Ok(Some(res));
            }
            if let Some(notices) = &self.notices
                && let Some(value) = notices.handle(c, r)?
            {
                return Ok(Some(value));
            }
            if let Some(tasks) = &self.tasks
                && tasks.available(c)
                && let Some(value) = tasks.handle(c, r).await?
            {
                return Ok(Some(value));
            }
            if let Some(artifacts) = &self.artifacts
                && let Some(value) = artifacts.handle(c, r).await?
            {
                return Ok(Some(value));
            }
            if let Some(apps) = &self.apps
                && let Some(value) = apps.handle_app(c, r)?
            {
                return Ok(Some(value));
            }
            self.displays.handle(c, r)
        })
    }
    fn stopped(&self, c: &RunContext) {
        if let Some(notices) = &self.notices {
            notices.stopped(c);
        }
        if let Some(tasks) = &self.tasks {
            tasks.stopped(c);
        }
        self.displays.stopped(c);
        if let Some(apps) = &self.apps {
            apps.stopped(c);
        }
        if let Some(artifacts) = &self.artifacts {
            artifacts.stopped(c);
        }
    }
    fn owned_panes(&self, c: &RunContext) -> Vec<String> {
        self.displays.owned_panes(c)
    }
    fn close_owned(&self, c: &RunContext, pane: &str) {
        self.displays.close_owned(c, pane);
    }
    fn send_owned_action(
        &self,
        c: &RunContext,
        target: sodashitsu_display::Target,
        send: &mut dyn FnMut() -> sodashitsu_extension_host::controller::ports::ActionDelivery,
    ) -> sodashitsu_extension_host::controller::ports::ActionDelivery {
        self.displays.send_owned_action(c, target, send)
    }
    fn send_owned_app_call(
        &self,
        c: &RunContext,
        id: sodashitsu_apps::Id,
        target: &sodashitsu_apps::CallTarget,
        send: &mut dyn FnMut() -> sodashitsu_extension_host::controller::ports::ActionDelivery,
    ) -> sodashitsu_extension_host::controller::ports::ActionDelivery {
        self.apps.as_ref().map_or(
            sodashitsu_extension_host::controller::ports::ActionDelivery::Stale,
            |apps| apps.send_app_call(c, id, target, send),
        )
    }
    fn app_call_not_sent(
        &self,
        c: &RunContext,
        id: sodashitsu_apps::Id,
        target: &sodashitsu_apps::CallTarget,
    ) {
        if let Some(apps) = &self.apps {
            apps.app_not_sent(c, id, target);
        }
    }
    fn is_screen(&self, client: &str) -> bool {
        self.clients.is_live_connection(client)
    }
}
pub(super) fn scope(scope: Scope) -> &'static str {
    match scope {
        Scope::User => "user",
        Scope::Project => "project",
    }
}
pub(super) fn decision(decision: Decision) -> &'static str {
    match decision {
        Decision::Eligible => "eligible",
        Decision::Disabled => "disabled",
        Decision::Pending => "pending",
        Decision::Denied => "denied",
    }
}
pub(super) fn candidate(controller: &Controller, key: &str) -> Result<Value> {
    let (d, record) = controller.candidate_snapshot(key).ok_or(Error::NotFound)?;
    let saved=record.as_ref().map(|r| {
        let state=match r.decision(){sodashitsu_extension_host::trust::Decision::Approved{..}=>"approved",sodashitsu_extension_host::trust::Decision::Denied{..}=>"denied"};
        json!({"state":state,"digest":r.decision().digest().to_hex(),"at_ms":r.decision().at_ms().to_string(),"comparison_entry":r.decision().comparison_entry().map(|e|e.to_value())})
    });
    let value = json!({"key":d.key,"digest":d.digest.to_hex(),"scope":scope(d.scope),"root":d.root,
        "config_path":d.config_path.to_string_lossy(),"entry":d.entry.to_value(),"decision":decision(d.decision),"disabled_by_user":d.disabled_by_user,"group_writable":d.group_writable,"saved_approval":saved});
    if serde_json::to_vec(&value)
        .map_err(|_| Error::Internal)?
        .len()
        > 160 * 1024
    {
        return Err(Error::ObservationLimit);
    }
    Ok(value)
}
pub(super) fn apply(controller: &Controller, request: &ChangeRequest) -> Result<WriteTicket> {
    // Recheck inside this effect owner, not just during HTTP admission.
    request.grant.check()?;
    let client = request.grant.id().to_string();
    match request.change {
        Change::Enabled { enabled } => {
            controller.set_enabled(&client, &request.key, request.digest, enabled)
        }
        Change::Approve {} => controller.decide(&client, &request.key, request.digest, true),
        Change::Deny {} => controller.decide(&client, &request.key, request.digest, false),
        Change::RevokeRecord {} => controller.revoke_record(&client, &request.key, request.digest),
        Change::Revoke {} => {
            let d = controller
                .registration(&request.key)
                .ok_or(Error::NotFound)?;
            if d.digest != request.digest {
                return Err(Error::Conflict);
            }
            if d.scope != Scope::Project {
                return Err(Error::InvalidInput);
            }
            controller.revoke(
                &client,
                d.root.as_deref().ok_or(Error::Internal)?,
                d.entry.id(),
            )
        }
    }
    .map_err(controller_error)
}
