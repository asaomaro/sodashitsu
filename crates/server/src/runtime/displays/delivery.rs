use super::view_api::ViewLease;
use super::{Broker, Business, Error, Id, Result, Target, ViewAuthor, core_error, view, workspace};
use serde_json::{Value, json};
use sodashitsu_domain::SessionDocument;
use sodashitsu_extension_host::controller::{
    model::{Authority, Workspace},
    ports::RunContext,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Weak},
};

// 本文/author dataや旧documentの強参照をtokenへ渡さない。
pub(super) struct MetadataFence {
    document: Weak<SessionDocument>,
    targets: BTreeMap<Id, Target>,
    visible: Vec<Target>,
    bindings: Vec<(RunContext, String, Workspace)>,
    #[cfg(target_os = "linux")]
    pane_authors: BTreeMap<Id, Arc<crate::runtime::panes::DisplayAuthor>>,
    policy: bool,
}
#[derive(Clone, Copy)]
pub(in crate::runtime) struct Outbound {
    subscription: Id,
    message: Id,
}
impl super::State {
    fn live_display_views(&self) -> Vec<uuid::Uuid> {
        self.views
            .slots
            .iter()
            .filter(|(_, slot)| slot.subscription.is_some() && slot.grant.check().is_ok())
            .map(|(connection, _)| *connection)
            .collect()
    }

    fn queue_display_data(
        &mut self,
        prepared: sodashitsu_display::PreparedSend,
        candidates: Vec<uuid::Uuid>,
    ) -> Business<usize> {
        let metadata = prepared.metadata();
        let target = metadata.target();
        let data_json = prepared.data().to_json().map_err(core_error)?;
        // Reserve all message IDs before enqueueing so allocation cannot leave a partial acceptance.
        let mut messages = Vec::new();
        for connection in candidates {
            let Some(subscription) = self
                .views
                .slots
                .get(&connection)
                .and_then(|slot| slot.subscription.as_ref())
            else {
                continue;
            };
            if !subscription.current_ready(target)
                || !subscription.panes.contains(&target.pane())
                || !subscription.capabilities.accepts(metadata)
            {
                continue;
            }
            let message_id = Id::new().map_err(core_error)?;
            let encoded: Arc<str> = json!({
                "event": "display_message", "subscription": subscription.id, "message_id": message_id,
                "pane_id": target.pane(), "id": target.id(), "version": target.version(), "data_json": data_json
            }).to_string().into();
            messages.push((
                connection,
                view::Queued {
                    target,
                    message_id,
                    encoded,
                },
            ));
        }
        let mut queued = 0;
        for (connection, message) in messages {
            if self
                .views
                .slots
                .get_mut(&connection)
                .and_then(|slot| slot.subscription.as_mut())
                .is_some_and(|subscription| subscription.enqueue(message))
            {
                queued += 1;
            }
        }
        Ok(queued)
    }
}

impl Broker {
    pub(super) fn send(
        &self,
        context: &RunContext,
        input: sodashitsu_display::Send,
    ) -> Business<Value> {
        let queued = self.in_pane(
            context,
            input.pane(),
            Some(sodashitsu_extension_host::registration::Allow::ScriptHtml),
            |state, owner, now, _| {
                let prepared = state
                    .model
                    .prepare_send(owner, input, now)
                    .map_err(core_error)?;
                state.queue_display_data(prepared, state.live_display_views())
            },
        )?;
        Ok(self.display_data_receipt(queued))
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn pane_send(
        &self,
        author: &crate::runtime::panes::DisplayAuthor,
        input: sodashitsu_display::Send,
        version: sodashitsu_protocol::pane_invocation::display::Version,
    ) -> std::result::Result<Value, sodashitsu_protocol::pane_invocation::Failure> {
        use super::pane_author::{display_failure, pane_target};
        use sodashitsu_protocol::pane_invocation::Failure;

        let target = pane_target(author.pane, version)?;
        let queued = self.in_pane_location(author, |state, now| {
            // Checking web grants can take the Clients mutex. Do it before taking the PTY gate.
            let candidates = state.live_display_views();
            author
                .while_current(|| {
                    if !state.model.script_enabled() {
                        return Err(Failure::Unauthorized);
                    }
                    let current = state.model.observe(target, now).map_err(display_failure)?;
                    if current.metadata().owner().id() != author.id
                        || current.metadata().name() != input.name()
                    {
                        return Err(Failure::NotFound);
                    }
                    let prepared = state
                        .model
                        .prepare_send(author.id, input, now)
                        .map_err(display_failure)?;
                    state
                        .queue_display_data(prepared, candidates)
                        .map_err(|_| Failure::Unavailable)
                })
                .ok_or(Failure::StalePane)?
        })?;
        Ok(self.display_data_receipt(queued))
    }

    fn display_data_receipt(&self, queued: usize) -> Value {
        if queued > 0 {
            self.changed.send_replace(());
        }
        json!({"queued": queued})
    }
}
impl ViewLease {
    pub(in crate::runtime) fn changed(&self) -> Result<tokio::sync::watch::Receiver<()>> {
        Ok(self.broker()?.changed.subscribe())
    }
    pub(in crate::runtime) fn deadline_in(&self) -> Result<Option<std::time::Duration>> {
        let broker = self.broker()?;
        let now = broker.clock.monotonic_ms();
        self.deadline().map(|deadline| {
            deadline.map(|deadline| std::time::Duration::from_millis(deadline.saturating_sub(now)))
        })
    }
    pub(in crate::runtime) fn deadline(&self) -> Result<Option<u64>> {
        let broker = self.broker()?;
        let state = broker.state.lock().map_err(|_| Error::Internal)?;
        let slot = state
            .views
            .slots
            .get(&self.connection)
            .filter(|slot| slot.epoch == self.epoch)
            .ok_or(Error::Closed)?;
        slot.grant.check()?;
        Ok(slot
            .subscription
            .as_ref()
            .and_then(|sub| sub.active.as_ref())
            .map(|flight| flight.deadline))
    }
    pub(in crate::runtime) fn next(&self) -> Result<Option<Outbound>> {
        let broker = self.broker()?;
        let expected = broker.source.current()?;
        let mut state = broker.state.lock().map_err(|_| Error::Internal)?;
        let now = broker.now().map_err(|_| Error::Internal)?;
        let slot = state
            .views
            .slots
            .get_mut(&self.connection)
            .filter(|slot| slot.epoch == self.epoch)
            .ok_or(Error::Closed)?;
        slot.grant.check()?;
        let Some(subscription) = slot.subscription.as_mut() else {
            return Ok(None);
        };
        if subscription.expired(now) {
            return Err(Error::ObservationLimit);
        }
        if let Some(flight) = &subscription.active {
            return Ok((!flight.accepted).then_some(Outbound {
                subscription: subscription.id,
                message: flight.message_id,
            }));
        }
        if subscription
            .document
            .upgrade()
            .is_none_or(|doc| !Arc::ptr_eq(&doc, &expected))
        {
            subscription.metadata_dirty = true;
        }
        if !subscription.queued.is_empty()
            && (!subscription.metadata_dirty || !subscription.prefer_metadata)
        {
            subscription.begin_data(now)?;
            return Ok(subscription.active.as_ref().map(|flight| Outbound {
                subscription: subscription.id,
                message: flight.message_id,
            }));
        }
        if !subscription.metadata_dirty {
            return Ok(None);
        }
        let panes = subscription.panes.clone();
        let caps = subscription.capabilities;
        let subscription_id = subscription.id;
        let targets = state.targets.clone();
        let policy = state.model.script_enabled();
        let mut visible = Vec::new();
        let mut bindings = Vec::new();
        #[cfg(target_os = "linux")]
        let mut pane_authors = BTreeMap::new();
        let mut displays = Vec::new();
        for metadata in state.metadata(now).map_err(|_| Error::Internal)? {
            let target = metadata.target();
            if !panes.contains(&target.pane()) || !caps.accepts(&metadata) {
                continue;
            }
            let Some(author) = state.author(metadata.owner().id()) else {
                continue;
            };
            let Ok(binding) = workspace(&expected, target.pane()) else {
                continue;
            };
            match author {
                ViewAuthor::Extension(context) => {
                    bindings.push((context, target.pane().to_string(), binding))
                }
                #[cfg(target_os = "linux")]
                ViewAuthor::Pane(author) => {
                    if author.pane != target.pane()
                        || !super::pane_author::has_terminal(&expected, author.pane)
                        || author.while_current(|| ()).is_none()
                    {
                        continue;
                    }
                    pane_authors.insert(author.id, author);
                }
            }
            visible.push(target);
            displays.push(metadata);
        }
        let id = Id::new().map_err(|_| Error::Internal)?;
        let encoded:Arc<str>=json!({"event":"displays_changed","subscription":subscription_id,"message_id":id,"epoch":state.model.epoch(),"displays":displays}).to_string().into();
        let sub = state
            .views
            .slots
            .get_mut(&self.connection)
            .and_then(|slot| slot.subscription.as_mut())
            .ok_or(Error::Closed)?;
        sub.begin_metadata(id, encoded, now)?;
        sub.document = Arc::downgrade(&expected);
        sub.active.as_mut().expect("begun metadata").fence = Some(Arc::new(MetadataFence {
            document: Arc::downgrade(&expected),
            targets,
            visible,
            bindings,
            #[cfg(target_os = "linux")]
            pane_authors,
            policy,
        }));
        Ok(Some(Outbound {
            subscription: subscription_id,
            message: id,
        }))
    }
    /// poll_ready等は呼出前に行う。callbackは同期transport受付だけとし再入/await/通知禁止。
    pub(in crate::runtime) fn deliver(
        &self,
        token: Outbound,
        send: impl FnOnce(&str) -> Result<()>,
    ) -> Result<bool> {
        self.deliver_inner(
            token,
            send,
            #[cfg(test)]
            || {},
        )
    }

    fn deliver_inner(
        &self,
        token: Outbound,
        send: impl FnOnce(&str) -> Result<()>,
        #[cfg(test)] before_transport: impl FnOnce(),
    ) -> Result<bool> {
        let broker = self.broker()?;
        let (kind, fence, context) = {
            let state = broker.state.lock().map_err(|_| Error::Internal)?;
            let sub = state
                .views
                .slots
                .get(&self.connection)
                .filter(|slot| slot.epoch == self.epoch)
                .and_then(|slot| slot.subscription.as_ref())
                .filter(|sub| sub.id == token.subscription)
                .ok_or(Error::Conflict)?;
            let Some(flight) = sub
                .active
                .as_ref()
                .filter(|flight| flight.message_id == token.message && !flight.accepted)
            else {
                return Ok(false);
            };
            let context = match flight.kind {
                view::MessageKind::Data(target) => state
                    .model
                    .observe(target, broker.now().map_err(|_| Error::Internal)?)
                    .ok()
                    .and_then(|snapshot| state.author(snapshot.metadata().owner().id())),
                _ => None,
            };
            (flight.kind, flight.fence.clone(), context)
        };
        let expected = broker.source.current()?;
        let bindings = match (&context, kind) {
            (Some(ViewAuthor::Extension(context)), view::MessageKind::Data(target)) => vec![(
                context.clone(),
                target.pane().to_string(),
                workspace(&expected, target.pane()).map_err(|_| Error::NotFound)?,
            )],
            (_, view::MessageKind::Data(_)) => Vec::new(),
            _ => fence
                .as_ref()
                .map(|fence| fence.bindings.clone())
                .ok_or(Error::Internal)?,
        };
        let refs: Vec<_> = bindings
            .iter()
            .map(|(context, pane, workspace)| (&context.authority, pane.as_str(), workspace))
            .collect();
        let result = Authority::with_pane_bindings(&refs, || {
            broker.source.with_current(&expected, || {
                let mut state = broker.state.lock().map_err(|_| Error::Internal)?;
                let now = broker.now().map_err(|_| Error::Internal)?;
                let valid = match kind {
                    view::MessageKind::Metadata => fence.as_ref().is_some_and(|fence| {
                        fence
                            .document
                            .upgrade()
                            .is_some_and(|doc| Arc::ptr_eq(&doc, &expected))
                            && fence.targets == state.targets
                            && fence.policy == state.model.script_enabled()
                            && fence
                                .visible
                                .iter()
                                .all(|target| state.model.observe(*target, now).is_ok())
                    }),
                    view::MessageKind::Data(target) => {
                        let found = match &context {
                            Some(ViewAuthor::Extension(_)) => true,
                            #[cfg(target_os = "linux")]
                            Some(ViewAuthor::Pane(author)) => {
                                author.pane == target.pane()
                                    && super::pane_author::has_terminal(&expected, author.pane)
                            }
                            None => false,
                        };
                        found && state.model.observe(target, now).is_ok()
                    }
                };
                let slot = state
                    .views
                    .slots
                    .get_mut(&self.connection)
                    .filter(|slot| slot.epoch == self.epoch)
                    .ok_or(Error::Closed)?;
                slot.grant.check()?;
                let sub = slot
                    .subscription
                    .as_mut()
                    .filter(|sub| sub.id == token.subscription)
                    .ok_or(Error::Conflict)?;
                let ready = match kind {
                    view::MessageKind::Data(target) => sub.current_ready(target),
                    _ => true,
                };
                let Some(flight) = sub
                    .active
                    .as_mut()
                    .filter(|flight| flight.message_id == token.message && !flight.accepted)
                else {
                    return Ok(false);
                };
                if !valid || !ready {
                    return Ok(false);
                }
                if now.monotonic_ms() >= flight.deadline {
                    return Err(Error::ObservationLimit);
                }
                let deadline = now
                    .monotonic_ms()
                    .checked_add(view::ACK_MS)
                    .ok_or(Error::ObservationLimit)?;
                let encoded = flight.encoded.as_deref().ok_or(Error::Conflict)?;
                #[cfg(test)]
                before_transport();
                let receipt = slot.grant.publish(|| {
                    #[cfg(target_os = "linux")]
                    return match &fence {
                        Some(fence) => {
                            hold_pane_authors(&mut fence.pane_authors.values(), || send(encoded))
                        }
                        None => match &context {
                            Some(ViewAuthor::Pane(author)) => {
                                author.while_current(|| send(encoded))
                            }
                            _ => Some(send(encoded)),
                        },
                    };
                    #[cfg(not(target_os = "linux"))]
                    Some(send(encoded))
                })?;
                let Some(receipt) = receipt else {
                    return Ok(false);
                };
                receipt?;
                flight.accepted = true;
                flight.deadline = deadline;
                // transport受付後はpayload/fenceの保持をやめ、ACK creditだけを持つ。
                flight.encoded = None;
                flight.fence = None;
                Ok(true)
            })
        });
        let delivered = match result {
            Ok(Ok(result)) => result,
            Ok(Err(error)) => Err(error),
            Err(_) => Ok(false),
        }?;
        if !delivered {
            let mut state = broker.state.lock().map_err(|_| Error::Internal)?;
            if let Some(sub) = state
                .views
                .slots
                .get_mut(&self.connection)
                .filter(|slot| slot.epoch == self.epoch)
                .and_then(|slot| slot.subscription.as_mut())
                .filter(|sub| sub.id == token.subscription)
                && sub
                    .active
                    .as_ref()
                    .is_some_and(|flight| flight.message_id == token.message && !flight.accepted)
            {
                let flight = sub.active.take().expect("matched flight");
                if matches!(flight.kind, view::MessageKind::Data(_)) {
                    sub.bytes -= flight.bytes;
                }
                sub.metadata_dirty = true;
            }
        }
        Ok(delivered)
    }
}

#[cfg(target_os = "linux")]
fn hold_pane_authors<'a, T>(
    authors: &mut impl Iterator<Item = &'a Arc<crate::runtime::panes::DisplayAuthor>>,
    send: impl FnOnce() -> T,
) -> Option<T> {
    match authors.next() {
        Some(author) => author
            .while_current(|| hold_pane_authors(authors, send))
            .flatten(),
        None => Some(send()),
    }
}

#[cfg(all(test, target_os = "linux"))]
mod pane_tests {
    use super::*;
    use crate::{
        auth::RevocationSink,
        runtime::{
            http::AgentHttpFixture,
            pane_invocation::{Authenticated, test_reporter::prompt_reporter},
        },
    };
    use sodashitsu_display::Command;
    use sodashitsu_protocol::pane_invocation::{Capability, Operation, Request, display};
    use std::time::Duration;
    use tokio::time::Instant;

    #[tokio::test]
    async fn revoked_real_view_cannot_accept_pane_metadata_after_earlier_grant_check() {
        let fixture = AgentHttpFixture::new().await;
        let scope = prompt_reporter(&fixture, fixture.pane, fixture.run).await;
        let shared = &fixture.server.shared;
        let request = Request {
            target: scope.target,
            capability: Capability::new(*scope.capability.bytes()),
            operation: Operation::Display(display::Operation::List),
        };
        let author = Arc::new(
            shared
                .panes
                .display_author(Authenticated::for_test(
                    request,
                    Instant::now() + Duration::from_secs(2),
                ))
                .await
                .unwrap(),
        );
        let params = json!({"paneId":author.pane, "name":"live","kind":"panel","format":"text","content":"body"});
        let command = Command::from_value("display.set", Some(&params)).unwrap();
        shared.displays.pane_command(author, command).unwrap();
        let secret = fixture.secret();
        let client = shared
            .clients
            .register(&shared.auth, secret.clone())
            .unwrap();
        let view = shared
            .displays
            .attach_view(client.grant(&shared.auth).unwrap())
            .unwrap();
        view.subscribe(&json!({"pane_ids":[fixture.pane], "capabilities":{
            "panel":true,"band":true,"actions":true,"script_html":true,"collapse":true,
        }}))
        .unwrap();
        let out = view.next().unwrap().unwrap();
        let result = view.deliver_inner(out, |_| Ok(()), || shared.clients.revoked(&secret));
        assert_eq!(result, Err(Error::Unauthorized));
        drop(view);
        drop(client);
        fixture.finish().await;
    }
}
