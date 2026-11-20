use super::{Broker, Closed, Id, State, Status, core_error};
use crate::runtime::{Error, panes::DisplayAuthor};
use futures_util::{StreamExt, stream::FuturesUnordered};
use serde_json::{Value, json};
use sodashitsu_display::{Command, Now, Owner, limits};
use sodashitsu_protocol::pane_invocation::Failure;
use std::{collections::BTreeSet, future::Future, pin::Pin, sync::Arc};
use tokio::sync::{OwnedSemaphorePermit, mpsc};

type Local<T> = Result<T, Failure>;
type PendingRuns =
    FuturesUnordered<Pin<Box<dyn Future<Output = (Id, OwnedSemaphorePermit)> + Send>>>;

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
    /// Hold Source and the run only across one nonblocking socket write.
    pub(in crate::runtime) fn publish_for_pane<T>(
        &self,
        author: &DisplayAuthor,
        write: impl FnOnce() -> T,
    ) -> Option<T> {
        if self.clients.status() != Status::Running {
            return None;
        }
        let expected = self.source.current().ok()?;
        if !has_terminal(&expected, author.pane) {
            return None;
        }
        self.source
            .with_current(&expected, || author.while_current(write))
            .ok()
            .flatten()
    }

    fn in_pane_run<T>(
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
                author
                    .while_current(|| operation(&mut state, now))
                    .ok_or(Failure::StalePane)?
            })
            .map_err(runtime_failure)?
    }

    pub(in crate::runtime) fn pane_command(
        &self,
        author: Arc<DisplayAuthor>,
        command: Command,
    ) -> Local<Value> {
        let (result, events, changed) = self.in_pane_run(&author, |state, now| {
            let expired = state.model.expire(now).map_err(display_failure)?;
            let mut changed = !expired.is_empty();
            let mut events = state.removed(expired);
            let result = match command {
                Command::Features => {
                    let mut features =
                        vec!["panel", "band", "text", "markdown", "html", "collapse"];
                    if state.model.script_enabled() {
                        features.push("script-html");
                    }
                    Ok(
                        json!({"features": features, "scriptEnabled": state.model.script_enabled(),
                       "limits": limits::wire(), "epoch": state.model.epoch(),
                       "renderers": state.views.counts(&BTreeSet::from([author.pane]))}),
                    )
                }
                Command::Set(input) => {
                    self.install_pane(state, now, &author, input)
                        .map(|display| {
                            state.installed(display.target());
                            changed = true;
                            json!({"display": display, "epoch": state.model.epoch(),
                       "renderers": state.views.counts(&BTreeSet::from([author.pane]))})
                        })
                }
                Command::List(pane) if pane == author.pane => {
                    if state.pane_authors.contains_key(&author.id) {
                        state
                            .model
                            .list(author.id, pane, now)
                            .map(|list| json!({"displays": list}))
                            .map_err(display_failure)
                    } else {
                        Ok(json!({"displays": []}))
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
        })?;
        self.announce(events, changed);
        result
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
                state.pane_authors.insert(author.id, author.clone());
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
