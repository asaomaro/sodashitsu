#![cfg(all(feature = "controller", target_os = "linux", target_env = "gnu"))]
//! Actual process/weak-link/typed transport contract, not the future App Broker/API.
mod store_common;
use serde_json::{Value, json};
use sodashitsu_apps::{AppCall, CallTarget, Id, OperationName};
use sodashitsu_extension_host::controller::{
    Controller, Error, Options,
    model::{Pane, SessionSnapshot, Workspace},
    ports::{
        ActionDelivery, BusinessError, Features, HandlerFuture, NoServices, OwnedEvent, Ports,
        RunContext,
    },
};
use std::{
    fs,
    sync::{Arc, Mutex},
    time::Duration,
};
use store_common::{Temp, directory, mode};
use tokio::sync::oneshot;
const WS: &str = "11111111-1111-4111-8111-111111111111";
const PANE: &str = "22222222-2222-4222-8222-222222222222";
struct Current {
    expected: Option<CallTarget>,
    enqueued: bool,
    observed: Option<oneshot::Sender<(bool, Value)>>,
}
struct Probe {
    base: NoServices,
    context: Mutex<Option<oneshot::Sender<RunContext>>>,
    current: Mutex<Current>,
}
impl Ports for Probe {
    fn features(&self, c: &RunContext) -> Result<Features, BusinessError> {
        if let Some(sender) = self.context.lock().unwrap().take() {
            let _ = sender.send(c.clone());
        }
        let mut features = self.base.features(c)?;
        features.events.push("app.call".into());
        features.methods.push("probe".into());
        Ok(features)
    }
    fn handle<'a>(
        &'a self,
        c: &'a RunContext,
        r: &'a sodashitsu_extension_host::request::Request,
    ) -> HandlerFuture<'a> {
        if r.method() != "probe" {
            return self.base.handle(c, r);
        }
        Box::pin(async move {
            let event = r
                .params()
                .and_then(|p| p.get("event"))
                .cloned()
                .ok_or_else(BusinessError::internal)?;
            let mut current = self.current.lock().unwrap();
            let enqueued = current.enqueued;
            if let Some(observed) = current.observed.take() {
                let _ = observed.send((enqueued, event));
            }
            Ok(Some(json!({"received":true})))
        })
    }
    fn send_owned_app_call(
        &self,
        _: &RunContext,
        _: Id,
        target: &CallTarget,
        send: &mut dyn FnMut() -> ActionDelivery,
    ) -> ActionDelivery {
        let mut current = self.current.lock().unwrap();
        if current.enqueued || current.expected.as_ref() != Some(target) {
            return ActionDelivery::Stale;
        }
        let actual = send();
        if actual == ActionDelivery::Accepted {
            current.enqueued = true;
        }
        actual
    }
}
#[tokio::test]
async fn weak_link_delivers_one_large_typed_call_to_an_actual_peer_and_preserves_uint64() {
    let temp = Temp::new();
    let state = temp.0.join("state");
    let session = temp.0.join("session");
    directory(&state);
    directory(&session);
    let script = temp.0.join("peer.py");
    fs::write(&script,r#"import sys,json
for line in sys.stdin:
    value=json.loads(line)
    if value.get('type')=='app.call':
        print(json.dumps({'id':'33333333-3333-4333-8333-333333333333','method':'probe','params':{'event':value}},ensure_ascii=False),flush=True)
"#).unwrap();
    mode(&script, 0o600);
    let config = state.join("extensions.json");
    fs::write(&config,json!({"schema_version":1,"extensions":[{"id":"fixture","execution":{"kind":"native","program":"/usr/bin/python3","args":[script]}}]}).to_string()).unwrap();
    mode(config, 0o600);
    let (context, receive_context) = oneshot::channel();
    let (observed, receive_observed) = oneshot::channel();
    let probe = Arc::new(Probe {
        base: NoServices::new().unwrap(),
        context: Mutex::new(Some(context)),
        current: Mutex::new(Current {
            expected: None,
            enqueued: false,
            observed: Some(observed),
        }),
    });
    let controller =
        Controller::with_ports(Options::new(state, session, temp.0.clone()), probe.clone())
            .unwrap();
    controller
        .publish_snapshot(SessionSnapshot {
            workspaces: vec![Workspace {
                id: WS.into(),
                cwd: temp.0.to_str().unwrap().into(),
                project_dir: None,
            }],
            panes: vec![Pane {
                id: PANE.into(),
                workspace_id: WS.into(),
                value: json!({"id":PANE,"workspaceId":WS}),
            }],
        })
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            match controller.start().await {
                Err(Error::Busy) => tokio::task::yield_now().await,
                result => break result.unwrap(),
            }
        }
    })
    .await
    .unwrap();
    let context = tokio::time::timeout(Duration::from_secs(3), receive_context).await;
    let context = match context {
        Ok(Ok(value)) => value,
        _ => {
            assert!(controller.stop().await.complete);
            panic!("peer admission context missing");
        }
    };
    let target=CallTarget::from_value(json!({"workspace_id":WS,"tab_id":Id::new().unwrap(),"pane_id":PANE,"instance_id":Id::new().unwrap(),"run_id":context.authority.run_id().as_str(),"registration_version":Id::new().unwrap(),"extension_key":context.app_declarations().key()})).unwrap();
    probe.current.lock().unwrap().expected = Some(target.clone());
    let call = AppCall::new(
        Id::new().unwrap(),
        OperationName::parse("transport").unwrap(),
        target,
        json!({"u":u64::MAX,"text":"x".repeat(64*1024-40)}),
    )
    .unwrap();
    let original = serde_json::to_value(&call).unwrap();
    assert!(call.encode().unwrap().len() > 64 * 1024);
    let link = controller.link();
    let event = OwnedEvent::from_app_call(call).unwrap();
    let post = context
        .authority
        .with_pane(PANE, || {
            link.owned_event_deferred(context.authority.run_id(), event)
        })
        .unwrap();
    let accepted = post.accepted();
    let notified = post.notify();
    let received = tokio::time::timeout(Duration::from_secs(3), receive_observed).await;
    assert!(controller.stop().await.complete);
    assert_eq!(controller.live_children(), 0);
    assert!(accepted && notified);
    let (enqueued, value) = received.unwrap().unwrap();
    assert!(enqueued);
    assert_eq!(value, original);
    assert_eq!(value["params"]["u"].as_u64(), Some(u64::MAX));
}
