mod body;
mod journal;
mod mutations;
#[cfg(target_os = "linux")]
pub(super) mod pane_author;
#[cfg(target_os = "linux")]
mod pane_events;
mod ports;
mod screen;
pub(in crate::runtime) use journal::Domain as OperationDomain;

mod delivery;
pub(in crate::runtime) mod settings;
mod view;
mod view_api;
use super::{
    Error, Result,
    lifecycle::{Clients, Status},
    panes::Source,
};
use serde_json::{Value, json};
use sodashitsu_display::{
    Closed, ClosedReason, Command, Id, Metadata, Model, Now, Owner, Scope, Target,
};
use sodashitsu_extension_host::{
    controller::{
        ControllerLink,
        model::{ModelError, Timestamp, Workspace},
        ports::{ActionDelivery, BusinessError, OwnedEvent, RunContext},
        runtime::Clock,
    },
    registration::{Allow, Scope as RegistrationScope},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, OnceLock, Weak},
    time::Duration,
};
use tokio::{
    sync::{Notify, watch},
    task::JoinHandle,
};

type Business<T> = std::result::Result<T, BusinessError>;
struct State {
    model: Model,
    contexts: BTreeMap<Id, RunContext>,
    #[cfg(target_os = "linux")]
    pane_authors: BTreeMap<Id, pane_author::PaneRun>,
    // 本文やmetadataの別保存は持たず、現在Modelを参照する有限indexだけを持つ。
    targets: BTreeMap<Id, Target>,
    issuance: Vec<Id>,
    views: view::Views,
    app_faces: BTreeMap<Id, sodashitsu_apps::Id>,
    preferences: Option<settings::Loaded>,
}
#[derive(Clone)]
enum ViewAuthor {
    Extension(RunContext),
    #[cfg(target_os = "linux")]
    Pane(Arc<super::panes::DisplayAuthor>),
}

impl State {
    fn author(&self, id: Id) -> Option<ViewAuthor> {
        #[cfg(target_os = "linux")]
        if let Some(author) = self.pane_authors.get(&id) {
            return Some(ViewAuthor::Pane(author.proof.clone()));
        }
        self.contexts.get(&id).cloned().map(ViewAuthor::Extension)
    }

    fn installed(&mut self, target: Target) {
        if !self.targets.contains_key(&target.id()) {
            self.issuance.push(target.id());
        }
        self.targets.insert(target.id(), target);
        self.views.replaced(target);
    }

    fn metadata(&self, now: Now) -> Business<Vec<Metadata>> {
        let mut metadata = Vec::with_capacity(self.targets.len());
        for id in &self.issuance {
            let Some(target) = self.targets.get(id) else {
                continue;
            };
            match self.model.observe(*target, now) {
                Ok(snapshot) => metadata.push(snapshot.metadata().clone()),
                Err(
                    sodashitsu_display::Error::NotFound | sodashitsu_display::Error::ScriptDisabled,
                ) => {}
                Err(error) => return Err(core_error(error)),
            }
        }
        Ok(metadata)
    }
    fn removed(&mut self, closed: Vec<Closed>) -> Vec<(RunContext, Closed)> {
        closed
            .into_iter()
            .filter_map(|closed| {
                let target = closed.metadata().target();
                self.views.remove_target(target);
                if self.targets.get(&target.id()) == Some(&target) {
                    self.targets.remove(&target.id());
                    self.issuance.retain(|id| *id != target.id());
                    self.app_faces.remove(&target.id());
                }
                #[cfg(target_os = "linux")]
                if let Some(run) = self.pane_authors.get_mut(&closed.metadata().owner().id()) {
                    let _ = run.events.closed(&closed);
                    return None;
                }
                self.contexts
                    .get(&closed.metadata().owner().id())
                    .cloned()
                    .map(|context| (context, closed))
            })
            .collect()
    }
}
pub(super) struct Broker {
    source: Source,
    clients: Arc<Clients>,
    clock: Arc<dyn Clock>,
    state: Mutex<State>,
    link: OnceLock<ControllerLink>,
    preferences: OnceLock<settings::Preferences>,
    body_readers: Arc<tokio::sync::Semaphore>,
    #[cfg(target_os = "linux")]
    pane_runs: tokio::sync::mpsc::Sender<pane_author::WatchRun>,
    #[cfg(target_os = "linux")]
    pane_run_slots: Arc<tokio::sync::Semaphore>,
    #[cfg(target_os = "linux")]
    pane_waiters: Arc<pane_author::Waiters>,
    operations: journal::Journal,
    changed: watch::Sender<()>,
    wake: Arc<Notify>,
    join: tokio::sync::Mutex<Option<JoinHandle<()>>>,
}
fn unavailable() -> BusinessError {
    BusinessError::new("unavailable", "display service is unavailable")
}
fn runtime_error(_: Error) -> BusinessError {
    unavailable()
}
fn scope_error(error: ModelError) -> BusinessError {
    match error {
        ModelError::OutOfScope => BusinessError::new(
            "out_of_scope",
            "pane is outside the current extension scope",
        ),
        _ => unavailable(),
    }
}
fn core_error(error: sodashitsu_display::Error) -> BusinessError {
    use sodashitsu_display::Error as E;
    let (code, message) = match error {
        E::Invalid => ("invalid_input", "invalid display input"),
        E::Limit => ("input_limit", "display budget exceeded"),
        E::Unsupported => ("unsupported", "display operation is not available"),
        E::Entropy => ("internal", "display identity generation failed"),
        E::NotFound => ("not_found", "display target not found"),
        E::Conflict => ("conflict", "display target conflicts with current state"),
        E::ScriptDisabled => ("script_disabled", "script display is disabled"),
        E::RateLimited => ("rate_limit", "display rate exceeded"),
    };
    BusinessError::new(code, message)
}
fn owner(context: &RunContext) -> Business<Owner> {
    Owner::new(
        Id::parse(context.authority.run_id().as_str()).map_err(core_error)?,
        &context.id,
        match context.scope {
            RegistrationScope::User => Scope::User,
            RegistrationScope::Project => Scope::Project,
        },
        context.allow.contains(&Allow::ScriptHtml),
    )
    .map_err(core_error)
}
fn workspace(document: &sodashitsu_domain::SessionDocument, pane: Id) -> Business<Workspace> {
    document
        .snapshot()
        .workspaces
        .iter()
        .find(|workspace| {
            workspace
                .tabs
                .iter()
                .any(|tab| tab.panes.iter().any(|p| p.id == pane.as_uuid()))
        })
        .map(|workspace| Workspace {
            id: workspace.id.to_string(),
            cwd: workspace.cwd.clone(),
            project_dir: workspace.project_dir.clone(),
        })
        .ok_or_else(|| BusinessError::new("not_found", "pane not found"))
}
impl Broker {
    /// Called only after Registry and Source guards, before Artifact state.
    pub(in crate::runtime) fn with_script_enabled<T>(
        &self,
        operation: impl FnOnce(sodashitsu_display::Id) -> Result<T>,
    ) -> Result<T> {
        let state = self.state.lock().map_err(|_| Error::Internal)?;
        if !state.model.script_enabled() || self.clients.status() != Status::Running {
            return Err(Error::Unauthorized);
        }
        let policy = state
            .preferences
            .as_ref()
            .ok_or(Error::Unauthorized)?
            .document
            .version;
        operation(policy)
    }
    pub fn new(source: Source, clients: Arc<Clients>, clock: Arc<dyn Clock>) -> Result<Arc<Self>> {
        #[cfg(target_os = "linux")]
        let (pane_runs, run_rx) =
            tokio::sync::mpsc::channel(sodashitsu_display::limits::OWNER_SLOTS);
        let broker = Arc::new(Self {
            source,
            clients,
            clock,
            state: Mutex::new(State {
                model: Model::new(Id::new().map_err(|_| Error::Internal)?),
                contexts: BTreeMap::new(),
                #[cfg(target_os = "linux")]
                pane_authors: BTreeMap::new(),
                targets: BTreeMap::new(),
                issuance: Vec::new(),
                views: view::Views::default(),
                app_faces: BTreeMap::new(),
                preferences: None,
            }),
            link: OnceLock::new(),
            preferences: OnceLock::new(),
            body_readers: Arc::new(tokio::sync::Semaphore::new(4)),
            #[cfg(target_os = "linux")]
            pane_runs,
            #[cfg(target_os = "linux")]
            pane_run_slots: Arc::new(tokio::sync::Semaphore::new(
                sodashitsu_display::limits::OWNER_SLOTS,
            )),
            #[cfg(target_os = "linux")]
            pane_waiters: Arc::new(pane_author::Waiters::default()),
            operations: journal::Journal::default(),
            changed: watch::channel(()).0,
            wake: Arc::new(Notify::new()),
            join: tokio::sync::Mutex::new(None),
        });
        let join = tokio::spawn(Self::run(
            Arc::downgrade(&broker),
            broker.source.changed(),
            broker.clients.subscribe(),
            broker.wake.clone(),
            #[cfg(target_os = "linux")]
            run_rx,
        ));
        *broker.join.try_lock().map_err(|_| Error::Internal)? = Some(join);
        Ok(broker)
    }
    #[cfg(test)]
    pub(in crate::runtime) fn app_face_references(&self) -> usize {
        self.state.lock().unwrap().app_faces.len()
    }
    pub fn bind(&self, link: ControllerLink) -> Result<()> {
        self.link.set(link).map_err(|_| Error::Conflict)
    }
    fn now(&self) -> Business<Now> {
        Now::new(self.clock.monotonic_ms(), self.clock.utc_ms()).map_err(core_error)
    }
    fn register(state: &mut State, context: &RunContext) -> Business<Id> {
        let owner = owner(context)?;
        let id = owner.id();
        state.model.register_owner(owner).map_err(core_error)?;
        state.contexts.entry(id).or_insert_with(|| context.clone());
        Ok(id)
    }
    fn in_pane<T>(
        &self,
        context: &RunContext,
        pane: Id,
        allow: Option<Allow>,
        operation: impl FnOnce(&mut State, Id, Now, &sodashitsu_domain::SessionDocument) -> Business<T>,
    ) -> Business<T> {
        let expected = self.source.current().map_err(runtime_error)?;
        let binding = workspace(&expected, pane)?;
        context
            .authority
            .with_pane_binding(&pane.to_string(), &binding, allow, || {
                self.source.with_current(&expected, || {
                    if self.clients.status() != Status::Running {
                        return Err(unavailable());
                    }
                    let mut state = self.state.lock().map_err(|_| BusinessError::internal())?;
                    let id = Self::register(&mut state, context)?;
                    let now = self.now()?;
                    operation(&mut state, id, now, &expected)
                })
            })
            .map_err(scope_error)?
            .map_err(runtime_error)?
    }
    fn announce(&self, closed: Vec<(RunContext, Closed)>, changed: bool) {
        // Registry/document/Modelのguardを抜けてから通知する。
        for (context, closed) in closed {
            let metadata = closed.metadata();
            let target = metadata.target();
            let at = match Timestamp::from_epoch_millis(closed.at_ms()) {
                Ok(at) => at.to_iso(),
                Err(_) => {
                    self.clients.fault();
                    continue;
                }
            };
            let event = OwnedEvent::from_value(
                json!({"type":"display.closed","paneId":target.pane(),"displayId":target.id(),"version":target.version(),"name":metadata.name(),"reason":closed.reason(),"at":at}),
            );
            match (self.link.get(), event) {
                (Some(link), Ok(event)) => {
                    let _ = link.owned_event(context.authority.run_id(), event);
                }
                _ => self.clients.fault(),
            }
        }
        if changed {
            self.changed.send_replace(());
            self.wake.notify_one();
        }
    }
    /// Small current-run counts for the extension settings catalog. The initial
    /// observation holds only the display lock; each final check follows the
    /// existing Registry -> Source -> display lock order.
    pub(in crate::runtime) fn extension_display_counts(&self) -> Option<BTreeMap<Id, usize>> {
        if self.clients.status() != Status::Running {
            return None;
        }
        let expected = self.source.current().ok()?;
        let candidates = {
            let state = self.state.lock().ok()?;
            let now = self.now().ok()?;
            let mut candidates = Vec::new();
            for target in state.targets.values().copied() {
                let snapshot = match state.model.observe(target, now) {
                    Ok(snapshot) => snapshot,
                    Err(
                        sodashitsu_display::Error::NotFound
                        | sodashitsu_display::Error::ScriptDisabled,
                    ) => continue,
                    Err(_) => return None,
                };
                let metadata = snapshot.metadata();
                if metadata.owner().scope() == Scope::Pane {
                    continue;
                }
                let Some(context) = state.contexts.get(&metadata.owner().id()) else {
                    continue;
                };
                let allow = (metadata.format() == sodashitsu_display::Format::ScriptHtml)
                    .then_some(Allow::ScriptHtml);
                candidates.push((target, metadata.owner().id(), context.clone(), allow));
            }
            candidates
        };
        self.source.with_current(&expected, || ()).ok()?;
        let mut counts = BTreeMap::new();
        for (target, owner_id, context, allow) in candidates {
            let Ok(binding) = workspace(&expected, target.pane()) else {
                continue;
            };
            let current = context.authority.with_pane_binding(
                &target.pane().to_string(),
                &binding,
                allow,
                || {
                    self.source.with_current(&expected, || {
                        if self.clients.status() != Status::Running {
                            return None;
                        }
                        let state = self.state.lock().ok()?;
                        let now = self.now().ok()?;
                        match state.model.observe(target, now) {
                            Ok(snapshot) => Some(
                                snapshot.metadata().owner().id() == owner_id
                                    && snapshot.metadata().owner().scope() != Scope::Pane
                                    && state.contexts.contains_key(&owner_id),
                            ),
                            Err(
                                sodashitsu_display::Error::NotFound
                                | sodashitsu_display::Error::ScriptDisabled,
                            ) => Some(false),
                            Err(_) => None,
                        }
                    })
                },
            );
            match current {
                Err(_) => continue, // run or its pane binding was revoked
                Ok(Err(_)) | Ok(Ok(None)) => return None,
                Ok(Ok(Some(false))) => continue,
                Ok(Ok(Some(true))) => *counts.entry(owner_id).or_insert(0) += 1,
            }
        }
        Some(counts)
    }
    pub fn display_features(&self, context: &RunContext) -> Business<Value> {
        let expected = self.source.current().map_err(runtime_error)?;
        context.authority.with_scoped_panes(|panes|self.source.with_current(&expected,|| {
            if self.clients.status()!=Status::Running {return Err(unavailable());}
            let mut state=self.state.lock().map_err(|_|BusinessError::internal())?;
            Self::register(&mut state,context)?;
            let panes=panes.iter().map(|pane|Id::parse(pane)).collect::<sodashitsu_display::Result<BTreeSet<_>>>().map_err(core_error)?;
            let mut formats=vec!["panel","band","text","markdown","html","actions","collapse"];
            if context.allow.contains(&Allow::ScriptHtml) {formats.push("script-html");}
            Ok(json!({"features":formats,"scriptEnabled":state.model.script_enabled(),"limits":sodashitsu_display::limits::wire(),
                "renderers":state.views.counts(&panes),"epoch":state.model.epoch()}))
        })).map_err(scope_error)?.map_err(runtime_error)?
    }
    pub fn handle(
        &self,
        context: &RunContext,
        request: &sodashitsu_extension_host::request::Request,
    ) -> Business<Option<Value>> {
        let command =
            Command::from_value(request.method(), request.params()).map_err(core_error)?;
        let pane = match &command {
            Command::Set(input) => input.pane(),
            Command::List(pane) => *pane,
            Command::Close(
                sodashitsu_display::Close::Named { pane, .. }
                | sodashitsu_display::Close::All { pane },
            ) => *pane,
            Command::Features => return self.display_features(context).map(Some),
            Command::Send(input) => return self.send(context, input.clone()).map(Some),
        };
        let allow=matches!(&command,Command::Set(input) if input.format()==sodashitsu_display::Format::ScriptHtml).then_some(Allow::ScriptHtml);
        let (result,closed,changed)=self.in_pane(context,pane,allow,|state,owner,now,document| {
            let expired=state.model.expire(now).map_err(core_error)?;let mut changed=!expired.is_empty();let mut closed=state.removed(expired);
            let result=match command {
                Command::Set(input)=>state.model.set(owner,input,now).map(|metadata|{
                    state.installed(metadata.target());changed=true;
                    if let Some(instance)=super::apps::face_binding(document,context,metadata.target().pane().as_uuid(),metadata.name().as_str()) {
                        state.app_faces.insert(metadata.target().id(),instance.instance);
                    }
                    json!({"display":metadata,"renderers":state.views.counts(&BTreeSet::from([pane])),"epoch":state.model.epoch()})
                }).map_err(core_error),
                Command::List(pane)=>state.model.list(owner,pane,now).map(|list|json!({"displays":list})).map_err(core_error),
                Command::Close(input)=>state.model.close(owner,input,now).map(|removed|{
                    let names:Vec<_>=removed.iter().map(|closed|closed.metadata().name().clone()).collect();changed|=!removed.is_empty();closed.extend(state.removed(removed));json!({"closed":names})
                }).map_err(core_error),
                _=>Err(BusinessError::internal()),
            };
            Ok((result,closed,changed))
        })?;
        self.announce(closed, changed);
        result.map(Some)
    }
    pub fn send_owned_action(
        &self,
        context: &RunContext,
        target: Target,
        send: &mut dyn FnMut() -> ActionDelivery,
    ) -> ActionDelivery {
        // pumpは既にRegistry guardを持つ。ここでは再度Authorityをlockしない。
        let expected = match self.source.current() {
            Ok(expected) => expected,
            Err(_) => return ActionDelivery::Stale,
        };
        if workspace(&expected, target.pane()).is_err() {
            return ActionDelivery::Stale;
        }
        self.source
            .with_current(&expected, || {
                if self.clients.status() != Status::Running {
                    return ActionDelivery::Stale;
                }
                let Ok(state) = self.state.lock() else {
                    return ActionDelivery::Stale;
                };
                let Ok(owner) = owner(context) else {
                    return ActionDelivery::Stale;
                };
                let Ok(now) = self.now() else {
                    return ActionDelivery::Stale;
                };
                state
                    .model
                    .with_current_action(owner.id(), target, now, send)
                    .unwrap_or(ActionDelivery::Stale)
            })
            .unwrap_or(ActionDelivery::Stale)
    }
    pub fn owned_panes(&self, context: &RunContext) -> Vec<String> {
        let observed = (|| {
            let owner = owner(context)?;
            let state = self.state.lock().map_err(|_| BusinessError::internal())?;
            let now = self.now()?;
            Ok::<_, BusinessError>(
                state
                    .metadata(now)?
                    .into_iter()
                    .filter(|metadata| metadata.owner().id() == owner.id())
                    .map(|metadata| metadata.target().pane().to_string())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
            )
        })();
        match observed {
            Ok(panes) => panes,
            Err(_) => {
                self.clients.fault();
                Vec::new()
            }
        }
    }
    pub fn stopped(&self, context: &RunContext) {
        let Ok(owner) = owner(context) else {
            self.clients.fault();
            return;
        };
        let result = (|| {
            let mut state = self.state.lock().map_err(|_| BusinessError::internal())?;
            let now = self.now()?;
            let removed = state
                .model
                .close_owner(owner.id(), now)
                .map_err(core_error)?;
            let events = state.removed(removed);
            state.contexts.remove(&owner.id());
            Ok(events)
        })();
        match result {
            Ok(events) => self.announce(events, true),
            Err::<_, BusinessError>(_) => self.clients.fault(),
        }
    }
    pub fn close_owned(&self, context: &RunContext, pane: &str) {
        let Ok(pane) = Id::parse(pane) else {
            return;
        };
        let Ok(expected) = self.source.current() else {
            self.clients.fault();
            return;
        };
        let in_scope = workspace(&expected, pane).ok().is_some_and(|binding| {
            context
                .authority
                .with_pane_binding(&pane.to_string(), &binding, None, || ())
                .is_ok()
        });
        if in_scope {
            return;
        }
        let observed = (|| {
            let state = self.state.lock().map_err(|_| BusinessError::internal())?;
            let now = self.now()?;
            let owner = owner(context)?;
            Ok::<_, BusinessError>(
                state
                    .metadata(now)?
                    .into_iter()
                    .filter(|meta| meta.owner().id() == owner.id() && meta.target().pane() == pane)
                    .map(|meta| meta.target())
                    .collect::<Vec<_>>(),
            )
        })();
        let targets = match observed {
            Ok(targets) => targets,
            Err(_) => {
                self.clients.fault();
                return;
            }
        };
        let result = context.authority.with_run(|| {
            self.source.with_current(&expected, || {
                let mut state = self.state.lock().map_err(|_| BusinessError::internal())?;
                let now = self.now()?;
                let mut events = Vec::new();
                for target in targets {
                    if let Ok(closed) = state.model.dismiss(target, ClosedReason::OutOfScope, now) {
                        events.extend(state.removed(vec![closed]));
                    }
                }
                Ok::<_, BusinessError>(events)
            })
        });
        if let Ok(Ok(Ok(events))) = result {
            let changed = !events.is_empty();
            self.announce(events, changed);
        }
    }
    fn sweep(&self) -> Business<Option<Duration>> {
        let expected = self.source.current().map_err(runtime_error)?;
        let observed = self.source.with_current(&expected, || {
            let mut state = self.state.lock().map_err(|_| BusinessError::internal())?;
            let now = self.now()?;
            let previous = state.targets.len();
            let expired = state.model.expire(now).map_err(core_error)?;
            let mut events = state.removed(expired);
            let panes: BTreeSet<_> = expected
                .snapshot()
                .workspaces
                .iter()
                .flat_map(|workspace| &workspace.tabs)
                .flat_map(|tab| &tab.panes)
                .map(|pane| Id::from_uuid(pane.id))
                .collect::<sodashitsu_display::Result<_>>()
                .map_err(core_error)?;
            let removed = state
                .model
                .close_missing_panes(&panes, now)
                .map_err(core_error)?;
            events.extend(state.removed(removed));
            // Face-to-instance references are recorded synchronously at actual
            // display.set, so a coalesced Source watch cannot miss a short-lived
            // app binding. They never copy bodies or declarations.
            let stale = state
                .metadata(now)?
                .into_iter()
                .filter_map(|meta| {
                    let instance = state.app_faces.get(&meta.target().id())?;
                    let current = state.contexts.get(&meta.owner().id()).and_then(|context| {
                        super::apps::face_binding(
                            &expected,
                            context,
                            meta.target().pane().as_uuid(),
                            meta.name().as_str(),
                        )
                    });
                    (!current
                        .is_some_and(|binding| binding.instance == *instance && binding.available))
                    .then_some(meta.target())
                })
                .collect::<Vec<_>>();
            for target in stale {
                let closed = state
                    .model
                    .dismiss(target, ClosedReason::OutOfScope, now)
                    .map_err(core_error)?;
                events.extend(state.removed(vec![closed]));
            }
            Ok((
                events,
                state.contexts.values().cloned().collect::<Vec<_>>(),
                previous != state.targets.len(),
            ))
        });
        let (events, contexts, changed) = match observed {
            Ok(result) => result?,
            Err(Error::Conflict) => return Ok(Some(Duration::from_millis(1))),
            Err(error) => return Err(runtime_error(error)),
        };
        self.announce(events, changed);
        for context in contexts {
            for pane in self.owned_panes(&context) {
                self.close_owned(&context, &pane);
            }
        }
        let state = self.state.lock().map_err(|_| BusinessError::internal())?;
        Ok(state.model.next_deadline().map(|deadline| {
            Duration::from_millis(deadline.saturating_sub(self.clock.monotonic_ms()))
        }))
    }
    async fn run(
        weak: Weak<Self>,
        mut documents: watch::Receiver<Arc<sodashitsu_domain::SessionDocument>>,
        mut status: watch::Receiver<Status>,
        wake: Arc<Notify>,
        #[cfg(target_os = "linux")] mut run_rx: tokio::sync::mpsc::Receiver<pane_author::WatchRun>,
    ) {
        #[cfg(target_os = "linux")]
        let mut pane_runs = futures_util::stream::FuturesUnordered::new();
        loop {
            let Some(broker) = weak.upgrade() else {
                return;
            };
            if broker.clients.status() != Status::Running {
                return;
            }
            let wait = match broker.sweep() {
                Ok(wait) => wait,
                Err(_) => {
                    broker.clients.fault();
                    return;
                }
            };
            drop(broker);
            tokio::select! {
                ended = async {
                    #[cfg(target_os = "linux")]
                    { pane_author::next_ended(&mut run_rx, &mut pane_runs).await }
                    #[cfg(not(target_os = "linux"))]
                    { std::future::pending::<Id>().await }
                } => {
                    #[cfg(target_os = "linux")]
                    if let Some(broker) = weak.upgrade() {
                        broker.pane_run_ended(ended);
                    }
                    #[cfg(not(target_os = "linux"))]
                    let _ = ended;
                },
                _=status.changed()=>{},
                changed=documents.changed()=>{if changed.is_err() {return;}},
                _=wake.notified()=>{},
                _=async {match wait {Some(wait)=>tokio::time::sleep(wait).await,None=>std::future::pending().await}}=>{},
            }
        }
    }
    pub async fn wait_stopped(&self) -> Result<()> {
        let mut join = self.join.lock().await;
        let result = join.as_mut().ok_or(Error::Closed)?.await;
        join.take();
        result.map_err(|_| Error::ShutdownIncomplete)?;
        drop(join);
        if let Some(preferences) = self.preferences.get() {
            preferences.wait_stopped().await?;
        }
        Ok(())
    }
}
impl Drop for Broker {
    fn drop(&mut self) {
        self.wake.notify_one();
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;

#[cfg(all(test, target_os = "linux"))]
mod api_tests;

#[cfg(all(test, target_os = "linux"))]
mod ws_tests;
