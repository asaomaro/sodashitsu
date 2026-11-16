use super::{Broker, BusinessError, Error, Result, view, workspace};
use crate::runtime::lifecycle::{ConnectionGrant, MAX_CLIENTS};
use serde_json::Value;
#[cfg(test)]
use sodashitsu_display::Target;
use sodashitsu_display::{ActionRate, Id};
use std::{
    collections::BTreeSet,
    sync::{Arc, Weak},
};
use uuid::Uuid;

/// WS connection ownerだけが保持し、subscription解除では捨てない。
pub(in crate::runtime) struct ViewLease {
    broker: Weak<Broker>,
    pub(super) connection: Uuid,
    pub(super) epoch: Id,
}
impl ViewLease {
    pub(super) fn broker(&self) -> Result<Arc<Broker>> {
        self.broker.upgrade().ok_or(Error::Closed)
    }
    pub fn subscribe(&self, value: &Value) -> Result<Id> {
        self.broker()?
            .subscribe(self.connection, self.epoch, view::Subscribe::parse(value)?)
    }
    pub fn frame(&self, value: &Value) -> Result<bool> {
        self.broker()?
            .frame(self.connection, self.epoch, view::Frame::parse(value)?)
    }
    pub fn acknowledge(&self, value: &Value) -> Result<bool> {
        self.broker()?
            .acknowledge(self.connection, self.epoch, view::Ack::parse(value)?)
    }
}
impl Drop for ViewLease {
    fn drop(&mut self) {
        if let Some(broker) = self.broker.upgrade() {
            let removed = {
                let Ok(mut state) = broker.state.lock() else {
                    broker.clients.fault();
                    return;
                };
                if state
                    .views
                    .slots
                    .get(&self.connection)
                    .is_some_and(|slot| slot.epoch == self.epoch)
                {
                    state.views.slots.remove(&self.connection);
                    true
                } else {
                    false
                }
            };
            if removed {
                broker.changed.send_replace(());
            }
        }
    }
}
fn scope_error(_: sodashitsu_extension_host::controller::model::ModelError) -> Error {
    Error::Unauthorized
}
fn business_error(error: BusinessError) -> Error {
    match error.code.as_str() {
        "not_found" => Error::NotFound,
        "out_of_scope" => Error::Unauthorized,
        "conflict" => Error::Conflict,
        "rate_limit" | "input_limit" => Error::ObservationLimit,
        _ => Error::Unavailable,
    }
}
impl Broker {
    pub(in crate::runtime) fn attach_view(
        self: &Arc<Self>,
        grant: ConnectionGrant,
    ) -> Result<ViewLease> {
        grant.check()?;
        let connection = grant.id();
        let epoch = Id::new().map_err(|_| Error::Internal)?;
        let mut state = self.state.lock().map_err(|_| Error::Internal)?;
        if state.views.slots.contains_key(&connection) {
            return Err(Error::Conflict);
        }
        if state.views.slots.len() >= MAX_CLIENTS {
            return Err(Error::ObservationLimit);
        }
        state.views.slots.insert(
            connection,
            view::Slot {
                epoch,
                grant,
                actions: ActionRate::new(),
                body_readers: Arc::new(tokio::sync::Semaphore::new(2)),
                subscription: None,
            },
        );
        Ok(ViewLease {
            broker: Arc::downgrade(self),
            connection,
            epoch,
        })
    }
    fn subscribe(&self, connection: Uuid, epoch: Id, request: view::Subscribe) -> Result<Id> {
        let expected = self.source.current()?;
        let current: BTreeSet<_> = expected
            .snapshot()
            .workspaces
            .iter()
            .flat_map(|workspace| &workspace.tabs)
            .flat_map(|tab| &tab.panes)
            .map(|pane| Id::from_uuid(pane.id))
            .collect::<sodashitsu_display::Result<_>>()
            .map_err(|_| Error::Internal)?;
        if !request.panes.is_subset(&current) {
            return Err(Error::NotFound);
        }
        let subscription = Id::new().map_err(|_| Error::Internal)?;
        self.source.with_current(&expected, || {
            let mut state = self.state.lock().map_err(|_| Error::Internal)?;
            let slot = state
                .views
                .slots
                .get_mut(&connection)
                .filter(|slot| slot.epoch == epoch)
                .ok_or(Error::Closed)?;
            slot.grant.check()?;
            slot.subscription = if request.panes.is_empty() {
                None
            } else {
                Some(view::Subscription::new(subscription, request))
            };
            Ok(())
        })??;
        self.changed.send_replace(());
        Ok(subscription)
    }
    fn frame(&self, connection: Uuid, epoch: Id, request: view::Frame) -> Result<bool> {
        if request.state == view::FrameState::Closed {
            let changed = {
                let mut state = self.state.lock().map_err(|_| Error::Internal)?;
                let slot = state
                    .views
                    .slots
                    .get_mut(&connection)
                    .filter(|slot| slot.epoch == epoch)
                    .ok_or(Error::Closed)?;
                slot.grant.check()?;
                let subscription = slot
                    .subscription
                    .as_mut()
                    .filter(|subscription| subscription.id == request.subscription)
                    .ok_or(Error::Conflict)?;
                subscription.close_frame(request.target)
            };
            if changed {
                self.changed.send_replace(());
            }
            return Ok(changed);
        }
        let expected = self.source.current()?;
        let binding = workspace(&expected, request.target.pane()).map_err(business_error)?;
        let context = {
            let state = self.state.lock().map_err(|_| Error::Internal)?;
            let now = self.now().map_err(business_error)?;
            let snapshot = state
                .model
                .observe(request.target, now)
                .map_err(|_| Error::NotFound)?;
            state
                .contexts
                .get(&snapshot.metadata().owner().id())
                .cloned()
                .ok_or(Error::NotFound)?
        };
        context
            .authority
            .with_pane_binding(&request.target.pane().to_string(), &binding, None, || {
                self.source.with_current(&expected, || {
                    let mut state = self.state.lock().map_err(|_| Error::Internal)?;
                    let now = self.now().map_err(business_error)?;
                    let metadata = state
                        .model
                        .observe(request.target, now)
                        .map_err(|_| Error::NotFound)?
                        .metadata()
                        .clone();
                    let slot = state
                        .views
                        .slots
                        .get_mut(&connection)
                        .filter(|slot| slot.epoch == epoch)
                        .ok_or(Error::Closed)?;
                    slot.grant.check()?;
                    let subscription = slot
                        .subscription
                        .as_mut()
                        .filter(|subscription| subscription.id == request.subscription)
                        .ok_or(Error::Conflict)?;
                    if !subscription.panes.contains(&request.target.pane())
                        || !subscription.capabilities.accepts(&metadata)
                    {
                        return Err(Error::Unauthorized);
                    }
                    subscription.prepare(request.target)?;
                    Ok(true)
                })
            })
            .map_err(scope_error)???;
        Ok(true)
    }
    fn acknowledge(&self, connection: Uuid, epoch: Id, ack: view::Ack) -> Result<bool> {
        let mut state = self.state.lock().map_err(|_| Error::Internal)?;
        let slot = state
            .views
            .slots
            .get_mut(&connection)
            .filter(|slot| slot.epoch == epoch)
            .ok_or(Error::Closed)?;
        slot.grant.check()?;
        let Some(subscription) = slot
            .subscription
            .as_mut()
            .filter(|subscription| subscription.id == ack.subscription)
        else {
            return Ok(false);
        };
        Ok(subscription.acknowledge(ack.message_id))
    }
    #[cfg(test)]
    fn check_prepared(&self, grant: &ConnectionGrant, target: Target, action: bool) -> Result<()> {
        self.with_view_target(grant, target, true, action, |_, _, _, _, _| Ok(()))
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::{
        auth::{Command, Reply},
        runtime::{Config, Server, ServerHandle, auth_command, lifecycle::ClientLease, panes},
    };
    use serde_json::json;
    use sodashitsu_extension_host::request::parse_request;
    use std::{os::unix::fs::PermissionsExt, path::PathBuf, time::Duration};
    struct Screen {
        server: ServerHandle,
        path: PathBuf,
        client: Option<ClientLease>,
        view: Option<ViewLease>,
        pane: Id,
        target: Target,
    }
    impl Screen {
        async fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "soda-display-view-{}",
                sodashitsu_domain::new_id().unwrap()
            ));
            std::fs::create_dir(&path).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
            let file = path.join("extensions.json");
            std::fs::write(&file,json!({"schema_version":1,"extensions":[{"id":"fixture","allow":["script-html"],"execution":{"kind":"native","program":"/bin/sleep","args":["60"]}}]}).to_string()).unwrap();
            std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600)).unwrap();
            let mut server = Server::start(Config {
                state_dir: path.clone(),
                listen: "127.0.0.1:0".parse().unwrap(),
                tls: None,
            })
            .await
            .unwrap();
            let token = server.take_initial_token().unwrap();
            let secret = match auth_command(&server.shared.auth, Command::Login { token })
                .await
                .unwrap()
            {
                Reply::Login {
                    session_id: Some(secret),
                } => secret,
                _ => panic!("login failed"),
            };
            let response = server
                .shared
                .panes
                .call(
                    secret.clone(),
                    panes::Operation::Create {
                        cwd: path.to_str().unwrap().into(),
                        shell: "/bin/sh".into(),
                    },
                )
                .await
                .unwrap();
            let pane = Id::parse(response["pane_id"].as_str().unwrap()).unwrap();
            let client = server
                .shared
                .clients
                .register(&server.shared.auth, secret.clone())
                .unwrap();
            let view = server
                .shared
                .displays
                .attach_view(client.grant(&server.shared.auth).unwrap())
                .unwrap();
            let context = tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    if let Some(context) = server
                        .shared
                        .displays
                        .state
                        .lock()
                        .unwrap()
                        .contexts
                        .values()
                        .next()
                        .cloned()
                    {
                        break context;
                    }
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            let request=parse_request(&json!({"id":1,"method":"display.set","params":{"paneId":pane,"name":"status","kind":"panel","format":"text","content":"private"}}).to_string()).unwrap();
            let result = server
                .shared
                .displays
                .handle(&context, &request)
                .unwrap()
                .unwrap();
            let metadata = &result["display"];
            let target=Target::from_value(&json!({"pane_id":metadata["pane_id"],"id":metadata["id"],"version":metadata["version"]})).unwrap();
            Self {
                server,
                path,
                client: Some(client),
                view: Some(view),
                pane,
                target,
            }
        }
        fn subscribe(&self) -> Id {
            self.view.as_ref().unwrap().subscribe(&json!({"pane_ids":[self.pane],"capabilities":{"panel":true,"band":true,"actions":true,"script_html":true,"collapse":true}})).unwrap()
        }
        fn ready(&self, subscription: Id) -> Result<bool> {
            self.view.as_ref().unwrap().frame(&json!({"subscription":subscription,"pane_id":self.target.pane(),"id":self.target.id(),"version":self.target.version(),"state":"ready"}))
        }
        fn request(&self, method: &str, params: Value) -> Value {
            let context = self
                .server
                .shared
                .displays
                .state
                .lock()
                .unwrap()
                .contexts
                .values()
                .next()
                .cloned()
                .unwrap();
            let request =
                parse_request(&json!({"id":1,"method":method,"params":params}).to_string())
                    .unwrap();
            self.server
                .shared
                .displays
                .handle(&context, &request)
                .unwrap()
                .unwrap()
        }
        fn script(&mut self) {
            // T3 service契約のfixture。disk Preferences/HTTPの受入とは扱わない。
            let broker = &self.server.shared.displays;
            let mut state = broker.state.lock().unwrap();
            state
                .model
                .set_script_policy(true, broker.now().unwrap())
                .unwrap();
            drop(state);
            let result=self.request("display.set",json!({"paneId":self.pane,"name":"status","kind":"panel","format":"script-html","content":"<p>private</p>"}));
            self.target=Target::from_value(&json!({"pane_id":result["display"]["pane_id"],"id":result["display"]["id"],"version":result["display"]["version"]})).unwrap();
        }
        fn drain(&self) -> Value {
            let view = self.view.as_ref().unwrap();
            let token = view.next().unwrap().unwrap();
            let mut message = None;
            assert!(
                view.deliver(token, |encoded| {
                    message = Some(serde_json::from_str::<Value>(encoded).unwrap());
                    Ok(())
                })
                .unwrap()
            );
            message.unwrap()
        }
        fn ack(&self, message: &Value) -> bool {
            self.view.as_ref().unwrap().acknowledge(&json!({"subscription":message["subscription"],"message_id":message["message_id"]})).unwrap()
        }
        async fn finish(mut self) {
            drop(self.view.take());
            drop(self.client.take());
            assert!(self.server.shutdown().await.unwrap().complete);
            std::fs::remove_dir_all(self.path).unwrap();
        }
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn actual_connection_grant_and_prepared_frame_are_required_and_drop_reclaims_the_slot() {
        let mut screen = Screen::new().await;
        let broker = screen.server.shared.displays.clone();
        let grant = screen
            .client
            .as_ref()
            .unwrap()
            .grant(&screen.server.shared.auth)
            .unwrap();
        assert!(broker.check_prepared(&grant, screen.target, false).is_err());
        let subscription = screen.subscribe();
        assert!(broker.check_prepared(&grant, screen.target, false).is_err());
        assert!(screen.ready(subscription).unwrap());
        broker.check_prepared(&grant, screen.target, false).unwrap();
        let slot_id = grant.id();
        drop(screen.view.take());
        assert!(
            !broker
                .state
                .lock()
                .unwrap()
                .views
                .slots
                .contains_key(&slot_id)
        );
        assert!(broker.check_prepared(&grant, screen.target, false).is_err());
        screen.finish().await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn subscription_replacement_does_not_reset_connection_action_rate_or_accept_old_frames() {
        let screen = Screen::new().await;
        let grant = screen
            .client
            .as_ref()
            .unwrap()
            .grant(&screen.server.shared.auth)
            .unwrap();
        let first = screen.subscribe();
        screen.ready(first).unwrap();
        let broker = &screen.server.shared.displays;
        broker.check_prepared(&grant, screen.target, true).unwrap();
        // Rate境界はproducerの整数clock試験で検証済み。ここでは未来時刻の
        // sentinelを入れ、subscriptionの置換/解除がbucketをresetしないことを検査する。
        let mut sentinel = ActionRate::new();
        sentinel
            .admit(sodashitsu_display::Now::new(u64::MAX, 0).unwrap())
            .unwrap();
        broker
            .state
            .lock()
            .unwrap()
            .views
            .slots
            .get_mut(&grant.id())
            .unwrap()
            .actions = sentinel;
        let second = screen.subscribe();
        assert_ne!(first, second);
        assert_eq!(screen.ready(first), Err(Error::Conflict));
        screen.ready(second).unwrap();
        assert_eq!(
            broker.check_prepared(&grant, screen.target, true),
            Err(Error::Busy)
        );
        let epoch = screen.view.as_ref().unwrap().epoch;
        assert_eq!(
            broker.state.lock().unwrap().views.slots[&grant.id()].epoch,
            epoch
        );
        let cancelled=screen.view.as_ref().unwrap().subscribe(&json!({"pane_ids":[],"capabilities":{"panel":true,"band":true,"actions":true,"script_html":true,"collapse":true}})).unwrap();
        assert_ne!(cancelled, second);
        assert!(
            broker.state.lock().unwrap().views.slots[&grant.id()]
                .subscription
                .is_none()
        );
        screen.finish().await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn token_reset_rejects_the_old_lease_and_malformed_subscribe_cannot_replace_current_state()
     {
        let screen = Screen::new().await;
        let first = screen.subscribe();
        screen.ready(first).unwrap();
        assert!(
            screen
                .view
                .as_ref()
                .unwrap()
                .subscribe(&json!({"pane_ids":[screen.pane,screen.pane],"capabilities":{}}))
                .is_err()
        );
        screen.ready(first).unwrap();
        let token = screen.view.as_ref().unwrap().next().unwrap().unwrap();
        let _ = auth_command(&screen.server.shared.auth, Command::ResetToken)
            .await
            .unwrap();
        assert_eq!(screen.ready(first), Err(Error::Unauthorized));
        let mut callbacks = 0;
        assert!(
            screen
                .view
                .as_ref()
                .unwrap()
                .deliver(token, |_| {
                    callbacks += 1;
                    Ok(())
                })
                .is_err()
        );
        assert_eq!(callbacks, 0);
        assert!(screen.view.as_ref().unwrap().subscribe(&json!({"pane_ids":[],"capabilities":{"panel":false,"band":false,"actions":false,"script_html":false,"collapse":false}})).is_err());
        screen.finish().await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_send_counts_only_prepared_queue_acceptance_and_preserves_exact_integer_json() {
        let mut screen = Screen::new().await;
        screen.script();
        let subscription = screen.subscribe();
        let context = screen
            .server
            .shared
            .displays
            .state
            .lock()
            .unwrap()
            .contexts
            .values()
            .next()
            .cloned()
            .unwrap();
        assert_eq!(
            screen
                .server
                .shared
                .displays
                .display_features(&context)
                .unwrap()["renderers"]["panel"],
            1
        );
        assert_eq!(
            screen.request(
                "display.send",
                json!({"paneId":screen.pane,"name":"status","data":{"n":u64::MAX}})
            )["queued"],
            0
        );
        screen.ready(subscription).unwrap();
        let metadata = screen.drain();
        assert_eq!(metadata["event"], "displays_changed");
        assert!(metadata.get("content").is_none());
        assert!(screen.ack(&metadata));
        assert_eq!(
            screen.request(
                "display.send",
                json!({"paneId":screen.pane,"name":"status","data":{"max":u64::MAX,"min":i64::MIN}})
            )["queued"],
            1
        );
        let message = screen.drain();
        assert_eq!(message["event"], "display_message");
        let exact = message["data_json"].as_str().unwrap();
        assert!(exact.contains("18446744073709551615"));
        assert!(exact.contains("-9223372036854775808"));
        let view = screen.view.as_ref().unwrap();
        assert!(view.next().unwrap().is_none());
        assert!(view.deadline().unwrap().is_some());
        for _ in 0..15 {
            assert_eq!(
                screen.request(
                    "display.send",
                    json!({"paneId":screen.pane,"name":"status","data":0})
                )["queued"],
                1
            );
        }
        assert_eq!(
            screen.request(
                "display.send",
                json!({"paneId":screen.pane,"name":"status","data":0})
            )["queued"],
            0
        );
        // activeも16枠に数え、closed後も送信済みcreditは実ACKまで保持する。
        view.frame(&json!({"subscription":subscription,"pane_id":screen.target.pane(),"id":screen.target.id(),"version":screen.target.version(),"state":"closed"})).unwrap();
        let connection = screen.client.as_ref().unwrap().id();
        assert!(
            screen
                .server
                .shared
                .displays
                .state
                .lock()
                .unwrap()
                .views
                .slots[&connection]
                .subscription
                .as_ref()
                .unwrap()
                .bytes
                > 0
        );
        assert!(screen.ack(&message));
        assert_eq!(
            screen
                .server
                .shared
                .displays
                .state
                .lock()
                .unwrap()
                .views
                .slots[&connection]
                .subscription
                .as_ref()
                .unwrap()
                .bytes,
            0
        );
        screen.finish().await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn metadata_changed_after_preparation_is_not_delivered_and_unsent_old_data_is_reclaimed()
    {
        let mut screen = Screen::new().await;
        screen.script();
        let subscription = screen.subscribe();
        screen.ready(subscription).unwrap();
        let view = screen.view.as_ref().unwrap();
        let old = view.next().unwrap().unwrap();
        screen.request("display.set",json!({"paneId":screen.pane,"name":"status","kind":"panel","format":"text","content":"new"}));
        let mut calls = 0;
        assert!(
            !view
                .deliver(old, |_| {
                    calls += 1;
                    Ok(())
                })
                .unwrap()
        );
        assert_eq!(calls, 0);
        let current = screen.drain();
        assert_eq!(current["displays"][0]["format"], "text");
        assert!(screen.ack(&current));
        screen.script();
        let fresh = screen.subscribe();
        screen.ready(fresh).unwrap();
        let meta = screen.drain();
        screen.ack(&meta);
        screen.request(
            "display.send",
            json!({"paneId":screen.pane,"name":"status","data":"old"}),
        );
        let token = screen.view.as_ref().unwrap().next().unwrap().unwrap();
        screen.request("display.set",json!({"paneId":screen.pane,"name":"status","kind":"panel","format":"text","content":"last"}));
        assert!(
            !screen
                .view
                .as_ref()
                .unwrap()
                .deliver(token, |_| panic!("old author data reached transport"))
                .unwrap()
        );
        let connection = screen.client.as_ref().unwrap().id();
        assert_eq!(
            screen
                .server
                .shared
                .displays
                .state
                .lock()
                .unwrap()
                .views
                .slots[&connection]
                .subscription
                .as_ref()
                .unwrap()
                .bytes,
            0
        );
        screen.finish().await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn actual_encoded_data_budget_counts_outer_escaping_and_metadata_and_data_alternate() {
        let mut screen = Screen::new().await;
        screen.script();
        let subscription = screen.subscribe();
        screen.ready(subscription).unwrap();
        let meta = screen.drain();
        screen.ack(&meta);
        let data = "\"".repeat(20000);
        // native JSONは40KiB強、outer data_json encodingは80KiB強になる。
        for _ in 0..3 {
            assert_eq!(
                screen.request(
                    "display.send",
                    json!({"paneId":screen.pane,"name":"status","data":data})
                )["queued"],
                1
            );
        }
        assert_eq!(
            screen.request(
                "display.send",
                json!({"paneId":screen.pane,"name":"status","data":data})
            )["queued"],
            0
        );
        let first = screen.drain();
        assert_eq!(first["event"], "display_message");
        screen
            .server
            .shared
            .displays
            .state
            .lock()
            .unwrap()
            .views
            .slots
            .get_mut(&screen.client.as_ref().unwrap().id())
            .unwrap()
            .subscription
            .as_mut()
            .unwrap()
            .metadata_dirty = true;
        assert!(screen.ack(&first));
        let second = screen.drain();
        assert_eq!(second["event"], "displays_changed");
        assert!(screen.ack(&second));
        let third = screen.drain();
        assert_eq!(third["event"], "display_message");
        screen.finish().await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn ack_deadline_is_rebased_at_actual_synchronous_transport_acceptance() {
        let screen = Screen::new().await;
        screen.subscribe();
        let view = screen.view.as_ref().unwrap();
        let token = view.next().unwrap().unwrap();
        let before = view.deadline().unwrap().unwrap();
        tokio::time::sleep(Duration::from_millis(25)).await;
        let mut accepted = 0;
        let delivered = view
            .deliver(token, |_| {
                accepted += 1;
                Ok(())
            })
            .unwrap();
        let after = view.deadline().unwrap().unwrap();
        let remaining = view.deadline_in().unwrap().unwrap();
        screen.finish().await;
        assert!(delivered);
        assert_eq!(accepted, 1);
        assert!(after >= before + 10);
        assert!(remaining <= Duration::from_secs(3));
    }
}
