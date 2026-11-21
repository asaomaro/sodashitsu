use super::*;
use crate::web_preview::gateway::{Control, Gateway, Transport};
use sodashitsu_protocol::web_preview::{Name, Target, preparations};
use std::{collections::HashMap, future::Future};

const POLL: Duration = Duration::from_millis(500);
const ACTIVE_WINDOW: Duration = Duration::from_secs(11);
// Keep a clock-skew margin below the remote server's 30-minute ceiling.
const GATEWAY_LEASE: Duration = Duration::from_secs(29 * 60);

pub(super) async fn maintain(
    socket: Socket,
    attached: Attached,
    renewal: Duration,
    stop: impl Future<Output = io::Result<()>>,
) -> Result<(), Failure> {
    let (control, mut owner) = Control::start(socket);
    let mut session = Session {
        attached,
        control,
        gateways: HashMap::new(),
        pending: None,
        renewal,
        next_renew: Instant::now() + renewal,
        next_active: Instant::now() + POLL,
        next_work: Instant::now() + POLL,
        last_active: Instant::now(),
    };
    let mut owner_joined = false;
    let result = tokio::select! {
        biased;
        result = stop => result.map_err(Failure::io),
        result = &mut owner => {
            owner_joined = true;
            match result {
                Ok(value) => value.map_err(error),
                Err(_) => Err(client::network()),
            }
        }
        result = session.run() => result,
    };
    session.control.stop();
    let closing = session.gateways.into_values().map(Gateway::close);
    futures_util::future::join_all(closing).await;
    if !owner_joined {
        let _ = owner.await;
    }
    result
}

struct Session {
    attached: Attached,
    control: Control,
    gateways: HashMap<Uuid, Gateway>,
    pending: Option<Uuid>,
    renewal: Duration,
    next_renew: Instant,
    next_active: Instant,
    next_work: Instant,
    last_active: Instant,
}

enum Action {
    Renew,
    Active,
    Work,
    Publish(Uuid),
}

impl Session {
    async fn run(&mut self) -> Result<(), Failure> {
        let params = json!(self.attached.lease);
        loop {
            let publish = async {
                match self.pending {
                    Some(id) => id,
                    None => std::future::pending().await,
                }
            };
            let active_until = self.last_active + ACTIVE_WINDOW;
            let action = tokio::select! {
                biased;
                _ = tokio::time::sleep_until(active_until), if !self.gateways.is_empty() => return Err(client::network()),
                _ = tokio::time::sleep_until(self.next_active), if !self.gateways.is_empty() => Action::Active,
                _ = tokio::time::sleep_until(self.next_renew) => Action::Renew,
                id = publish => Action::Publish(id),
                _ = tokio::time::sleep_until(self.next_work) => Action::Work,
            };
            let watchdog = (!self.gateways.is_empty()).then_some(active_until);
            while_current(watchdog, self.execute(action, params.clone())).await?;
        }
    }

    async fn execute(&mut self, action: Action, params: Value) -> Result<(), Failure> {
        match action {
            Action::Active => self.reconcile(params).await?,
            Action::Renew => {
                self.next_renew = Instant::now() + self.renewal;
                let result = self
                    .control
                    .call(Method::PreviewRenew, params)
                    .await
                    .map_err(error)?;
                if Lease::parse(result).ok() != Some(self.attached.lease) {
                    return Err(client::network());
                }
            }
            Action::Work => {
                self.next_work = Instant::now() + POLL;
                match self.control.call(Method::PreviewWork, params).await {
                    Ok(work) => self.pending = job(work, self.attached.target)?,
                    Err(CallError::Rejected(code)) if changed(&code) => {}
                    Err(other) => return Err(error(other)),
                }
            }
            Action::Publish(id) => {
                self.pending = None;
                self.publish(id).await?;
            }
        }
        Ok(())
    }

    async fn reconcile(&mut self, params: Value) -> Result<(), Failure> {
        let queried_at = Instant::now();
        let result = self.control.call(Method::PreviewActive, params).await;
        self.next_active = Instant::now() + POLL;
        let result = match result {
            Ok(value) => value,
            Err(CallError::Rejected(code)) if changed(&code) => return Ok(()),
            Err(other) => return Err(error(other)),
        };
        let live = preparations::parse_active(result).map_err(|_| client::network())?;
        self.last_active = queried_at;
        let absent: Vec<_> = self
            .gateways
            .keys()
            .copied()
            .filter(|id| !live.contains(id))
            .collect();
        let closing: Vec<_> = absent
            .iter()
            .filter_map(|id| self.gateways.remove(id))
            .map(Gateway::close)
            .collect();
        futures_util::future::join_all(closing).await;
        Ok(())
    }

    async fn publish(&mut self, request_id: Uuid) -> Result<(), Failure> {
        if self.gateways.contains_key(&request_id)
            || self.gateways.len() >= preparations::MAX_REQUESTS
        {
            return Err(client::network());
        }
        let lease = self.attached.lease;
        let transport = Transport {
            control: self.control.clone(),
            lease,
            request_id,
            #[cfg(test)]
            request_timeout: None,
        };
        let gateway = Gateway::listen(&self.attached.origin, GATEWAY_LEASE, transport).await?;
        let mut params = serde_json::to_value(gateway.endpoint()).map_err(|_| client::network())?;
        params["request_id"] = json!(request_id);
        params["viewer_id"] = json!(lease.viewer_id);
        params["helper_id"] = json!(lease.helper_id);
        let queried_at = Instant::now();
        let result = self.control.call(Method::PreviewReady, params).await;
        match result {
            Ok(value) if value == json!({"ready":true}) => {
                if self.gateways.is_empty() {
                    self.last_active = queried_at;
                    self.next_active = Instant::now() + POLL;
                }
                self.gateways.insert(request_id, gateway);
                Ok(())
            }
            Err(CallError::Rejected(code)) if changed(&code) || code == "invalid_request" => {
                gateway.close().await;
                Ok(())
            }
            Ok(_) => Err(client::network()),
            Err(other) => Err(error(other)),
        }
    }
}

fn job(response: Value, target: Target) -> Result<Option<Uuid>, Failure> {
    let expected = client::network;
    let Value::Object(mut envelope) = response else {
        return Err(expected());
    };
    let value = envelope.remove("job").ok_or_else(expected)?;
    if !envelope.is_empty() {
        return Err(expected());
    }
    if value.is_null() {
        return Ok(None);
    }
    let Some(fields) = value.as_object().filter(|fields| fields.len() == 2) else {
        return Err(expected());
    };
    let Some(app) = value["app"].as_object().filter(|app| app.len() == 8) else {
        return Err(expected());
    };
    let app_target = json!(target);
    if ["workspace_id", "pane_id", "run_id"]
        .iter()
        .any(|key| app.get(*key) != app_target.get(*key))
        || ["id", "generation"].iter().any(|key| {
            app.get(*key)
                .and_then(Value::as_str)
                .and_then(parse_id)
                .is_none()
        })
        || !app
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|name| Name::parse(name).is_some())
        || !app
            .get("port")
            .and_then(Value::as_u64)
            .is_some_and(|port| (1..=65535).contains(&port))
        || app.get("state").and_then(Value::as_str) != Some("registered")
    {
        return Err(expected());
    }
    fields
        .get("request_id")
        .and_then(Value::as_str)
        .and_then(parse_id)
        .map(Some)
        .ok_or_else(expected)
}

fn changed(code: &str) -> bool {
    matches!(code, "preview_changed" | "preview_not_found")
}

async fn while_current<T>(
    deadline: Option<Instant>,
    action: impl Future<Output = Result<T, Failure>>,
) -> Result<T, Failure> {
    if let Some(deadline) = deadline {
        tokio::select! {
            biased;
            _ = tokio::time::sleep_until(deadline) => Err(client::network()),
            result = action => result,
        }
    } else {
        action.await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ws_client::tests::{pair, welcome};
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;

    #[tokio::test]
    async fn a_late_valid_reply_does_not_extend_snapshot_freshness() {
        let lease = Lease {
            viewer_id: Uuid::from_u128(4),
            helper_id: Uuid::from_u128(5),
        };
        let (socket, peer) = pair(true, welcome(), async |mut socket| {
            let request = socket.next().await.unwrap().unwrap();
            let request: Value = serde_json::from_str(request.to_text().unwrap()).unwrap();
            assert_eq!(request["method"], preparations::ACTIVE);
            tokio::time::sleep(Duration::from_millis(60)).await;
            socket
                .send(Message::Text(
                    json!({"id":request["id"],"result":{"active":[]}})
                        .to_string()
                        .into(),
                ))
                .await
                .unwrap();
        })
        .await;
        let (control, owner) = Control::start(socket.unwrap());
        let before = Instant::now();
        let mut session = Session {
            attached: Attached {
                lease,
                origin: "https://browser.test".into(),
                target: Target {
                    workspace_id: Uuid::from_u128(1),
                    pane_id: Uuid::from_u128(2),
                    run_id: Uuid::from_u128(3),
                },
            },
            control,
            gateways: HashMap::new(),
            pending: None,
            renewal: RENEWAL,
            next_renew: before + RENEWAL,
            next_active: before + POLL,
            next_work: before + POLL,
            last_active: before,
        };
        session.reconcile(json!(lease)).await.unwrap();
        assert!(session.last_active >= before);
        assert!(session.last_active.elapsed() >= Duration::from_millis(60));
        session.control.stop();
        owner.await.unwrap().unwrap();
        peer.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_pending_action_cannot_outlive_the_active_snapshot() {
        let until = Instant::now() + ACTIVE_WINDOW;
        let operation = async {
            tokio::time::sleep(Duration::from_secs(5)).await;
            Ok(Instant::now())
        };
        tokio::time::advance(ACTIVE_WINDOW - Duration::from_millis(10)).await;
        assert!(while_current(Some(until), operation).await.is_err());
        assert_eq!(Instant::now(), until);
    }
}
