use super::{
    Broker, Closed, Id, State, Status, Target, core_error,
    pane_events::{Events, Row},
};
use crate::runtime::{Error, panes::DisplayAuthor};
use futures_util::{StreamExt, stream::FuturesUnordered};
use serde_json::{Value, json};
use sodashitsu_display::{Command, Name, Now, Owner, limits};
use sodashitsu_protocol::pane_invocation::{
    Failure,
    display::{Version, Wait},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::{OwnedSemaphorePermit, mpsc},
    time::Instant,
};

type Local<T> = Result<T, Failure>;
type PendingRuns =
    FuturesUnordered<Pin<Box<dyn Future<Output = (Id, OwnedSemaphorePermit)> + Send>>>;

const WAITERS_PER_PANE: usize = 4;
const WAITERS_TOTAL: usize = 32;

pub(super) struct PaneRun {
    pub proof: Arc<DisplayAuthor>,
    pub events: Events,
}

#[derive(Default)]
pub(super) struct Waiters {
    slots: Mutex<BTreeMap<Id, usize>>,
}

pub(in crate::runtime) struct WaitSlot {
    owner: Arc<Waiters>,
    pane: Id,
}

impl Drop for WaitSlot {
    fn drop(&mut self) {
        let mut slots = self
            .owner
            .slots
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(slot) = slots.get_mut(&self.pane) {
            *slot -= 1;
            if *slot == 0 {
                slots.remove(&self.pane);
            }
        }
    }
}

pub(in crate::runtime) struct WaitReply {
    pub value: Value,
    pub policy: Option<Id>,
}

pub(super) struct WatchRun {
    author: Arc<DisplayAuthor>,
    permit: OwnedSemaphorePermit,
}

pub(super) async fn next_ended(rx: &mut mpsc::Receiver<WatchRun>, active: &mut PendingRuns) -> Id {
    loop {
        tokio::select! {
            Some((id, permit)) = active.next(), if !active.is_empty() => {
                drop(permit);
                return id;
            }
            Some(watch) = rx.recv() => active.push(Box::pin(async move {
                watch.author.ended().await;
                (watch.author.id, watch.permit)
            })),
            else => std::future::pending().await,
        }
    }
}

impl Broker {
    /// Keep Source, policy, service status and the pane run through one nonblocking socket write.
    pub(in crate::runtime) fn publish_for_pane<T>(
        &self,
        author: &DisplayAuthor,
        policy: Option<Id>,
        write: impl FnOnce() -> T,
    ) -> crate::runtime::Result<T> {
        let expected = self.source.current()?;
        if !has_terminal(&expected, author.pane) {
            return Err(Error::NotFound);
        }
        self.source.with_current(&expected, || {
            // This is a try-lock. In particular, never wait for the Clients mutex
            // while holding Source or display state.
            let checked = || {
                self.clients
                    .try_while_running(|| author.while_current(write).ok_or(Error::Closed))
            };
            if let Some(policy) = policy {
                let state = self.state.lock().map_err(|_| Error::Internal)?;
                if !state.model.script_enabled()
                    || state
                        .preferences
                        .as_ref()
                        .map(|loaded| loaded.document.version)
                        != Some(policy)
                {
                    return Err(Error::Unauthorized);
                }
                return checked();
            }
            checked()
        })?
    }

    fn in_pane_run<T>(
        &self,
        author: &DisplayAuthor,
        operation: impl FnOnce(&mut State, Now) -> Local<T>,
    ) -> Local<T> {
        self.in_pane_location(author, |state, now| {
            author
                .while_current(|| operation(state, now))
                .ok_or(Failure::StalePane)?
        })
    }

    pub(super) fn in_pane_location<T>(
        &self,
        author: &DisplayAuthor,
        operation: impl FnOnce(&mut State, Now) -> Local<T>,
    ) -> Local<T> {
        if self.clients.status() != Status::Running {
            return Err(Failure::Unavailable);
        }
        let expected = self.source.current().map_err(runtime_failure)?;
        if !has_terminal(&expected, author.pane) {
            return Err(Failure::StalePane);
        }
        self.source
            .with_current(&expected, || {
                let mut state = self.state.lock().map_err(|_| Failure::Unavailable)?;
                let now = self.now().map_err(|_| Failure::Unavailable)?;
                operation(&mut state, now)
            })
            .map_err(runtime_failure)?
    }

    pub(in crate::runtime) fn pane_command(
        &self,
        author: Arc<DisplayAuthor>,
        command: Command,
    ) -> Local<Value> {
        self.pane_command_using(author, command, |state, pane| {
            state.views.counts(&BTreeSet::from([pane]))
        })
    }

    fn pane_command_using(
        &self,
        author: Arc<DisplayAuthor>,
        command: Command,
        renderer_counts: impl FnOnce(&State, Id) -> super::view::Counts,
    ) -> Local<Value> {
        let (result, events, changed) = self.in_pane_location(&author, |state, now| {
            // Views::counts consults Clients. Keep this before the PTY gate so
            // local publication can take Clients then the same run without a cycle.
            let renderers = matches!(&command, Command::Features | Command::Set(_))
                .then(|| renderer_counts(state, author.pane));
            author.while_current(|| {
                let expired = state.model.expire(now).map_err(display_failure)?;
                let mut changed = !expired.is_empty();
                let mut events = state.removed(expired);
                let result = match command {
                    Command::Features => {
                        let mut features =
                            vec!["panel", "band", "text", "markdown", "html", "collapse", "actions", "wait", "events"];
                        if state.model.script_enabled() {
                            features.extend(["script-html", "send"]);
                        }
                        let mut wire_limits = limits::wire();
                        wire_limits["paneWaiters"] = json!(WAITERS_PER_PANE);
                        wire_limits["totalWaiters"] = json!(WAITERS_TOTAL);
                        wire_limits["eventRows"] = json!(super::pane_events::MAX_ROWS);
                        wire_limits["eventBytes"] = json!(super::pane_events::MAX_BYTES);
                        wire_limits["waitNames"] = json!(sodashitsu_protocol::pane_invocation::display::WAIT_NAMES);
                        Ok(
                            json!({"features": features, "scriptEnabled": state.model.script_enabled(),
                           "limits": wire_limits, "epoch": state.model.epoch(),
                           "renderers": renderers}),
                        )
                    }
                    Command::Set(input) => {
                        self.install_pane(state, now, &author, input)
                            .map(|display| {
                                state.installed(display.target());
                                changed = true;
                                let cursor = state.pane_authors[&author.id].events.cursor();
                                json!({"display": display, "epoch": state.model.epoch(), "cursor": cursor,
                           "renderers": renderers})
                            })
                    }
                    Command::List(pane) if pane == author.pane => {
                        if let Some(run) = state.pane_authors.get(&author.id) {
                            state.model.list(author.id, pane, now)
                                .map(|list| json!({"displays": list, "cursor": run.events.cursor(), "epoch": state.model.epoch()}))
                                .map_err(display_failure)
                        } else {
                            Ok(json!({"displays": [], "cursor": 0, "epoch": state.model.epoch()}))
                        }
                    }
                    Command::Close(input) => {
                        let removed = if state.pane_authors.contains_key(&author.id) {
                            state
                                .model
                                .close(author.id, input, now)
                                .map_err(display_failure)
                        } else {
                            Ok(Vec::<Closed>::new())
                        };
                        removed.map(|removed| {
                            let names: Vec<_> = removed
                                .iter()
                                .map(|closed| closed.metadata().name().clone())
                                .collect();
                            changed |= !removed.is_empty();
                            events.extend(state.removed(removed));
                            json!({"closed": names})
                        })
                    }
                    _ => Err(Failure::InvalidRequest),
                };
                Ok((result, events, changed))
            }).ok_or(Failure::StalePane)?
        })?;
        self.announce(events, changed);
        result
    }

    pub(in crate::runtime) fn reserve_pane_wait(&self, pane: Id) -> Local<WaitSlot> {
        let mut slots = self
            .pane_waiters
            .slots
            .lock()
            .map_err(|_| Failure::Unavailable)?;
        if slots.values().sum::<usize>() >= WAITERS_TOTAL {
            return Err(Failure::Busy);
        }
        let used = slots.entry(pane).or_default();
        if *used >= WAITERS_PER_PANE {
            return Err(Failure::Busy);
        }
        *used += 1;
        Ok(WaitSlot {
            owner: self.pane_waiters.clone(),
            pane,
        })
    }

    pub(in crate::runtime) async fn pane_wait(
        &self,
        author: &DisplayAuthor,
        wait: Wait,
    ) -> Local<WaitReply> {
        let names: Vec<_> = wait
            .names
            .iter()
            .map(|value| Name::parse(value).map_err(display_failure))
            .collect::<Local<_>>()?;
        if names
            .iter()
            .enumerate()
            .any(|(index, name)| names[..index].contains(name))
        {
            return Err(Failure::InvalidRequest);
        }
        let target = wait
            .expected
            .map(|version| pane_target(author.pane, version))
            .transpose()?;
        let deadline = Instant::now() + Duration::from_millis(wait.timeout_ms);
        let mut changed = self.changed.subscribe();
        let mut cursor = wait.after;
        loop {
            let observation = self.in_pane_run(author, |state, now| {
                let (row, next, dropped) = state
                    .pane_authors
                    .get(&author.id)
                    .map_or((None, 0, 0), |run| run.events.read(cursor, target, &names));
                if cursor > next {
                    return Err(Failure::InvalidRequest);
                }
                let replaced = target.is_some_and(|target| {
                    state.targets.get(&target.id()) != Some(&target)
                        || state
                            .model
                            .observe(target, now)
                            .is_ok_and(|current| current.metadata().owner().id() != author.id)
                });
                Ok((row, next, dropped, replaced))
            })?;
            let (row, next, dropped, replaced) = observation;
            if let Some(row) = row {
                return Ok(wait_result("event", next, dropped, Some(&row)));
            }
            if replaced {
                return Ok(wait_result("changed", next, dropped, None));
            }
            if dropped > 0 {
                return Ok(wait_result("overflow", next, dropped, None));
            }
            cursor = next;
            tokio::select! { biased;
                _ = author.ended() => return Err(Failure::StalePane),
                _ = tokio::time::sleep_until(deadline) => {
                    return Ok(wait_result("timeout", cursor, 0, None));
                }
                current = changed.changed() => current.map_err(|_| Failure::Unavailable)?,
            }
        }
    }

    fn install_pane(
        &self,
        state: &mut State,
        now: Now,
        author: &Arc<DisplayAuthor>,
        input: sodashitsu_display::Set,
    ) -> Local<sodashitsu_display::Metadata> {
        if state.pane_authors.contains_key(&author.id) {
            return state
                .model
                .set(author.id, input, now)
                .map_err(display_failure);
        }
        let permit = self
            .pane_run_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let watch = self.pane_runs.try_reserve().map_err(|_| Failure::Busy)?;
        let owner = Owner::pane(author.id, author.pane).map_err(display_failure)?;
        state.model.register_owner(owner).map_err(display_failure)?;
        match state.model.set(author.id, input, now) {
            Ok(display) => {
                state.pane_authors.insert(
                    author.id,
                    PaneRun {
                        proof: author.clone(),
                        events: Events::default(),
                    },
                );
                watch.send(WatchRun {
                    author: author.clone(),
                    permit,
                });
                Ok(display)
            }
            Err(error) => {
                state
                    .model
                    .close_owner(author.id, now)
                    .map_err(display_failure)?;
                Err(display_failure(error))
            }
        }
    }

    pub(super) fn pane_run_ended(&self, id: Id) {
        let result = (|| {
            let mut state = self
                .state
                .lock()
                .map_err(|_| super::BusinessError::internal())?;
            let removed = state
                .model
                .close_owner(id, self.now()?)
                .map_err(core_error)?;
            let changed = !removed.is_empty();
            let events = state.removed(removed);
            state.pane_authors.remove(&id);
            Ok::<_, super::BusinessError>((events, changed))
        })();
        match result {
            Ok((events, changed)) => self.announce(events, changed),
            Err(_) => self.clients.fault(),
        }
    }
}

fn wait_result(status: &str, cursor: u64, dropped: u64, row: Option<&Row>) -> WaitReply {
    WaitReply {
        value: json!({"status": status, "cursor": cursor, "dropped": dropped, "event": row.map(Row::value)}),
        policy: row.and_then(Row::policy),
    }
}

pub(super) fn pane_target(pane: Id, version: Version) -> Local<Target> {
    Ok(Target::new(
        pane,
        Id::from_uuid(version.id).map_err(display_failure)?,
        Id::from_uuid(version.version).map_err(display_failure)?,
    ))
}

pub(in crate::runtime) fn display_failure(error: sodashitsu_display::Error) -> Failure {
    use sodashitsu_display::Error as E;
    match error {
        E::Invalid | E::Limit | E::Unsupported => Failure::InvalidRequest,
        E::Entropy => Failure::Unavailable,
        E::NotFound => Failure::NotFound,
        E::Conflict => Failure::Conflict,
        E::ScriptDisabled => Failure::Unauthorized,
        E::RateLimited => Failure::Busy,
    }
}

fn runtime_failure(error: Error) -> Failure {
    match error {
        Error::Conflict => Failure::Conflict,
        _ => Failure::Unavailable,
    }
}

pub(super) fn has_terminal(document: &sodashitsu_domain::SessionDocument, pane: Id) -> bool {
    document
        .snapshot()
        .workspaces
        .iter()
        .flat_map(|workspace| &workspace.tabs)
        .flat_map(|tab| &tab.panes)
        .any(|entry| entry.id == pane.as_uuid() && entry.content.terminal().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::http::AgentHttpFixture;

    #[tokio::test]
    async fn pane_commands_check_real_renderer_grants_before_taking_the_run_gate() {
        use crate::runtime::pane_invocation::{Authenticated, test_reporter::prompt_reporter};
        use sodashitsu_protocol::pane_invocation::{Capability, Operation, Request, display};
        let fixture = AgentHttpFixture::new().await;
        let scope = prompt_reporter(&fixture, fixture.pane, fixture.run).await;
        let shared = &fixture.server.shared;
        let request = Request {
            target: scope.target,
            capability: Capability::new(*scope.capability.bytes()),
            operation: Operation::Display(display::Operation::Features),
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
        let client = shared
            .clients
            .register(&shared.auth, fixture.secret())
            .unwrap();
        let view = shared
            .displays
            .attach_view(client.grant(&shared.auth).unwrap())
            .unwrap();
        view.subscribe(&json!({"pane_ids":[fixture.pane], "capabilities":{
            "panel":true,"band":true,"actions":true,"script_html":true,"collapse":true,
        }}))
        .unwrap();
        let params = json!({"paneId": author.pane, "name": "probe", "kind": "panel", "format": "text", "content": "body"});
        let set = Command::from_value("display.set", Some(&params)).unwrap();
        for command in [Command::Features, set] {
            let response = shared
                .displays
                .pane_command_using(author.clone(), command, |state, pane| {
                    assert!(
                        author.run_unlocked_for_test(),
                        "renderer grant checked with the PTY gate held"
                    );
                    state.views.counts(&BTreeSet::from([pane]))
                })
                .unwrap();
            assert_eq!(response["renderers"]["panel"], 1);
        }
        drop(view);
        drop(client);
        fixture.finish().await;
    }

    #[tokio::test]
    async fn wait_slots_are_per_real_pane_and_globally_bounded_until_drop() {
        let fixture = AgentHttpFixture::new().await;
        let broker = &fixture.server.shared.displays;
        let first = Id::from_uuid(fixture.pane).unwrap();
        let mut holders = (0..WAITERS_PER_PANE)
            .map(|_| broker.reserve_pane_wait(first).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(broker.reserve_pane_wait(first).err(), Some(Failure::Busy));
        for _ in holders.len()..WAITERS_TOTAL {
            holders.push(broker.reserve_pane_wait(Id::new().unwrap()).unwrap());
        }
        let free = Id::new().unwrap();
        assert_eq!(broker.reserve_pane_wait(free).err(), Some(Failure::Busy));
        drop(holders.pop());
        assert!(broker.reserve_pane_wait(free).is_ok());
        drop(holders);
        assert!(broker.reserve_pane_wait(first).is_ok());
        fixture.finish().await;
    }
}
