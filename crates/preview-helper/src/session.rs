use super::*;
use crate::gateway::{Control, Gateway, Transport};
use sodashitsu_protocol::{
    pane_invocation::parse_id,
    web_preview::{Name, Target, preparations},
};
use std::{collections::HashMap, future::Future};

const POLL: Duration = Duration::from_millis(500);
const ACTIVE_WINDOW: Duration = Duration::from_secs(11);
// Keep a clock-skew margin below the remote server's 30-minute ceiling.
const GATEWAY_LEASE: Duration = Duration::from_secs(29 * 60);

pub(super) async fn maintain(
    socket: impl Rpc,
    attached: Attached,
    renewal: Duration,
    stop: impl Future<Output = io::Result<()>>,
) -> Result<(), Error> {
    let (control, mut owner) = Control::start(socket);
    let mut session = Session::new(attached, control, renewal);
    let mut owner_joined = false;
    let result = tokio::select! {
        biased;
        result = stop => result.map_err(Error::Io),
        result = &mut owner => {
            owner_joined = true;
            match result {
                Ok(value) => value.map_err(Error::Call),
                Err(_) => Err(Error::Unavailable),
            }
        }
        result = session.run() => result,
    };
    session.shutdown().await;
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

impl Drop for Session {
    fn drop(&mut self) {
        self.control.stop();
    }
}

enum Action {
    Renew,
    Active,
    Work,
    Publish(Uuid),
    Readiness {
        request_id: Uuid,
        navigation_id: Uuid,
    },
}

impl Session {
    fn new(attached: Attached, control: Control, renewal: Duration) -> Self {
        let now = Instant::now();
        Self {
            attached,
            control,
            gateways: HashMap::new(),
            pending: None,
            renewal,
            next_renew: now + renewal,
            next_active: now + POLL,
            next_work: now + POLL,
            last_active: now,
        }
    }

    async fn shutdown(&mut self) {
        self.control.stop();
        let closing = self.gateways.values_mut().map(Gateway::shutdown);
        futures_util::future::join_all(closing).await;
    }

    async fn run(&mut self) -> Result<(), Error> {
        let params = json!(self.attached.lease);
        loop {
            let publish = async {
                match self.pending {
                    Some(id) => id,
                    None => std::future::pending().await,
                }
            };
            let ready_navigation = async {
                self.gateways.iter().find_map(|(request, gateway)| {
                    gateway
                        .pending_navigation()
                        .map(|navigation| (*request, navigation))
                })
            };
            let active_until = self.last_active + ACTIVE_WINDOW;
            let action = tokio::select! {
                biased;
                _ = tokio::time::sleep_until(active_until), if !self.gateways.is_empty() => return Err(Error::Unavailable),
                _ = tokio::time::sleep_until(self.next_active), if !self.gateways.is_empty() => Action::Active,
                _ = tokio::time::sleep_until(self.next_renew) => Action::Renew,
                id = publish => Action::Publish(id),
                _ = tokio::time::sleep_until(self.next_work) => Action::Work,
                Some((request_id, navigation_id)) = ready_navigation => Action::Readiness { request_id, navigation_id },
            };
            let watchdog = (!self.gateways.is_empty()).then_some(active_until);
            while_current(watchdog, self.execute(action, params.clone())).await?;
        }
    }

    async fn execute(&mut self, action: Action, params: Value) -> Result<(), Error> {
        match action {
            Action::Active => self.reconcile(params).await?,
            Action::Renew => {
                self.next_renew = Instant::now() + self.renewal;
                let result = self
                    .control
                    .call(PreviewMethod::Renew, params)
                    .await
                    .map_err(Error::Call)?;
                if Lease::parse(result).ok() != Some(self.attached.lease) {
                    return Err(Error::Unavailable);
                }
            }
            Action::Work => {
                self.next_work = Instant::now() + POLL;
                match self.control.call(PreviewMethod::Work, params).await {
                    Ok(work) => self.pending = job(work, self.attached.target)?,
                    Err(CallError::Rejected(code)) if changed(&code) => {}
                    Err(other) => return Err(Error::Call(other)),
                }
            }
            Action::Publish(id) => {
                self.pending = None;
                self.publish(id).await?;
            }
            Action::Readiness {
                request_id,
                navigation_id,
            } => {
                self.report_navigation(request_id, navigation_id).await?;
            }
        }
        Ok(())
    }

    async fn reconcile(&mut self, params: Value) -> Result<(), Error> {
        let queried_at = Instant::now();
        let result = self.control.call(PreviewMethod::Active, params).await;
        self.next_active = Instant::now() + POLL;
        let result = match result {
            Ok(value) => value,
            Err(CallError::Rejected(code)) if changed(&code) => return Ok(()),
            Err(other) => return Err(Error::Call(other)),
        };
        let live = preparations::parse_active(result).map_err(|_| Error::Unavailable)?;
        self.last_active = queried_at;
        let closing = self
            .gateways
            .iter_mut()
            .filter(|(id, _)| !live.contains(id))
            .map(|(_, gateway)| gateway.shutdown());
        futures_util::future::join_all(closing).await;
        self.gateways.retain(|id, _| live.contains(id));
        Ok(())
    }

    async fn report_navigation(
        &mut self,
        request_id: Uuid,
        navigation_id: Uuid,
    ) -> Result<(), Error> {
        let lease = self.attached.lease;
        let reply = self
            .control
            .call(
                PreviewMethod::Readiness,
                json!({
                    "viewer_id":lease.viewer_id,"helper_id":lease.helper_id,"request_id":request_id,
                    "navigation_id":navigation_id,
                }),
            )
            .await;
        match reply {
            Ok(value) if value == json!({"recorded":true}) => {}
            Err(CallError::Rejected(code)) if changed(&code) => {}
            Ok(_) => return Err(Error::Unavailable),
            Err(other) => return Err(Error::Call(other)),
        }
        if let Some(gateway) = self.gateways.get(&request_id) {
            gateway.confirmed_navigation(navigation_id);
        }
        Ok(())
    }

    async fn publish(&mut self, request_id: Uuid) -> Result<(), Error> {
        if self.gateways.contains_key(&request_id)
            || self.gateways.len() >= preparations::MAX_REQUESTS
        {
            return Err(Error::Unavailable);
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
        let endpoint = serde_json::to_value(gateway.endpoint());
        let first = self.gateways.is_empty();
        self.gateways.insert(request_id, gateway);
        let mut params = endpoint.map_err(|_| Error::Unavailable)?;
        params["request_id"] = json!(request_id);
        params["viewer_id"] = json!(lease.viewer_id);
        params["helper_id"] = json!(lease.helper_id);
        let queried_at = Instant::now();
        let result = self.control.call(PreviewMethod::Ready, params).await;
        match result {
            Ok(value) if value == json!({"ready":true}) => {
                if first {
                    self.last_active = queried_at;
                    self.next_active = Instant::now() + POLL;
                }
                Ok(())
            }
            Err(CallError::Rejected(code)) if changed(&code) || code == "invalid_request" => {
                if let Some(gateway) = self.gateways.get_mut(&request_id) {
                    gateway.shutdown().await;
                    self.gateways.remove(&request_id);
                }
                Ok(())
            }
            Ok(_) => Err(Error::Unavailable),
            Err(other) => Err(Error::Call(other)),
        }
    }
}

fn job(response: Value, target: Target) -> Result<Option<Uuid>, Error> {
    let expected = || Error::Unavailable;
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
    action: impl Future<Output = Result<T, Error>>,
) -> Result<T, Error> {
    if let Some(deadline) = deadline {
        tokio::select! {
            biased;
            _ = tokio::time::sleep_until(deadline) => Err(Error::Unavailable),
            result = action => result,
        }
    } else {
        action.await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{pair, welcome};
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;

    #[tokio::test]
    async fn cancelling_a_pending_ready_keeps_the_listener_owned_until_shutdown() {
        use std::net::Ipv4Addr;
        use tokio::{net::TcpStream, sync::oneshot, time::timeout};

        let request_id = Uuid::from_u128(6);
        let (bound, address) = oneshot::channel();
        let (socket, peer) = pair(welcome(), move |mut socket| async move {
            let request = socket.next().await.unwrap().unwrap();
            let request: Value = serde_json::from_str(request.to_text().unwrap()).unwrap();
            assert_eq!(request["method"], "preview_helper_ready");
            assert_eq!(request["params"]["request_id"], json!(request_id));
            let origin = request["params"]["origin"].as_str().unwrap();
            let port: u16 = origin.rsplit_once(':').unwrap().1.parse().unwrap();
            let address = (Ipv4Addr::LOCALHOST, port);
            let listener = TcpStream::connect(address).await.unwrap();
            bound.send(address).unwrap();
            // Hold Ready until the actual management connection is closed.
            while socket.next().await.is_some_and(|message| message.is_ok()) {}
            drop(listener);
        })
        .await;
        let (control, owner) = Control::start(socket.unwrap());
        let attached = Attached {
            lease: Lease {
                viewer_id: Uuid::from_u128(4),
                helper_id: Uuid::from_u128(5),
            },
            origin: "https://browser.test".into(),
            target: Target {
                workspace_id: Uuid::from_u128(1),
                pane_id: Uuid::from_u128(2),
                run_id: Uuid::from_u128(3),
            },
        };
        let mut session = Session::new(attached, control, RENEWAL);
        timeout(Duration::from_secs(3), async {
            let address = tokio::select! {
                result = session.publish(request_id) => panic!("unexpected Ready reply: {result:?}"),
                address = address => address.unwrap(),
            };
            assert!(session.gateways.contains_key(&request_id), "listener was detached while Ready was pending");
            session.shutdown().await;
            assert_eq!(TcpStream::connect(address).await.unwrap_err().kind(), io::ErrorKind::ConnectionRefused);
            owner.await.unwrap().unwrap();
            peer.await.unwrap();
        }).await.unwrap();
    }

    #[tokio::test]
    async fn a_definitive_readiness_reply_retires_only_one_observation() {
        let lease = Lease {
            viewer_id: Uuid::from_u128(4),
            helper_id: Uuid::from_u128(5),
        };
        let request = Uuid::from_u128(6);
        let other = Uuid::from_u128(7);
        let first = Uuid::from_u128(8);
        let next = Uuid::from_u128(9);
        let independent = Uuid::from_u128(10);
        let (observation, observe) =
            tokio::sync::oneshot::channel::<Box<dyn Fn() -> Option<Uuid> + Send>>();
        let (socket, peer) = pair(welcome(), move |mut socket| async move {
            let observe = observe.await.unwrap();
            for (request_id, navigation_id, reply) in [
                (
                    request,
                    first,
                    json!({"error":{"code":"preview_not_found"}}),
                ),
                (request, next, json!({"result":{"recorded":true}})),
                (other, independent, json!({"result":{"recorded":true}})),
            ] {
                let event = socket.next().await.unwrap().unwrap();
                let call: Value = serde_json::from_str(event.to_text().unwrap()).unwrap();
                assert_eq!(call["method"], "preview_helper_readiness");
                assert_eq!(
                    call["params"],
                    json!({"viewer_id":lease.viewer_id,"helper_id":lease.helper_id,
                    "request_id":request_id,"navigation_id":navigation_id})
                );
                if navigation_id == first {
                    assert_eq!(observe(), Some(first), "queue head before the remote reply");
                }
                let mut reply = reply;
                reply["id"] = call["id"].clone();
                socket
                    .send(Message::Text(reply.to_string().into()))
                    .await
                    .unwrap();
            }
            while socket.next().await.is_some() {}
        })
        .await;
        let (control, owner) = Control::start(socket.unwrap());
        let origin = "https://browser.test";
        let mut gateways = HashMap::new();
        for id in [request, other] {
            let transport = Transport {
                control: control.clone(),
                lease,
                request_id: id,
                request_timeout: None,
            };
            let gateway = Gateway::listen(origin, GATEWAY_LEASE, transport)
                .await
                .unwrap();
            gateways.insert(id, gateway);
        }
        let before = Instant::now();
        let mut session = Session {
            attached: Attached {
                lease,
                origin: origin.into(),
                target: Target {
                    workspace_id: Uuid::from_u128(1),
                    pane_id: Uuid::from_u128(2),
                    run_id: Uuid::from_u128(3),
                },
            },
            control,
            gateways,
            pending: None,
            renewal: POLL,
            next_renew: before,
            next_active: before,
            next_work: before,
            last_active: before,
        };
        let gateway = &session.gateways[&request];
        gateway.observe_navigation_for_test(first);
        gateway.observe_navigation_for_test(next);
        session.gateways[&other].observe_navigation_for_test(independent);
        assert_eq!(gateway.pending_navigation(), Some(first));
        observation
            .send(Box::new(gateway.navigation_probe()))
            .ok()
            .unwrap();
        session.report_navigation(request, first).await.unwrap();
        assert_eq!(session.gateways[&request].pending_navigation(), Some(next));
        assert_eq!(
            session.gateways[&other].pending_navigation(),
            Some(independent)
        );
        session.report_navigation(request, next).await.unwrap();
        assert_eq!(session.gateways[&request].pending_navigation(), None);
        session.report_navigation(other, independent).await.unwrap();
        assert_eq!(session.gateways[&other].pending_navigation(), None);
        session.control.stop();
        for gateway in std::mem::take(&mut session.gateways).into_values() {
            gateway.close().await;
        }
        let _ = owner.await;
        peer.await.unwrap();
    }

    #[tokio::test]
    async fn a_late_valid_reply_does_not_extend_snapshot_freshness() {
        let lease = Lease {
            viewer_id: Uuid::from_u128(4),
            helper_id: Uuid::from_u128(5),
        };
        let (socket, peer) = pair(welcome(), async |mut socket| {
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
