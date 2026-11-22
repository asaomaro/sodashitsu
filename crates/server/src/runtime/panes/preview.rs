//! Preview candidates and viewer permissions are scoped to current runs.
use crate::runtime::{
    agents, bridge::realm::WeakActor, http::preview_origin::PreviewOrigin, lifecycle::RunSendGate,
};
use sodashitsu_protocol::web_preview::{
    App, Command, Failure, PANE_APPS, Registration, Reply, Selection, State, Target,
    helper::{self, Attached, Lease, Request as HelperRequest},
    managed, pane_open,
    preparations::Request as PreparationRequest,
    viewers::Request as ViewerRequest,
};
use std::{sync::Arc, time::Instant};
use uuid::Uuid;

const SERVER_APPS: usize = 32;

pub(super) mod preparations;
mod viewers;

pub(in crate::runtime) struct Pending {
    pub(in crate::runtime) run: super::BindingRun,
    pub(in crate::runtime) result: Result<Reply, Failure>,
}

pub(in crate::runtime) enum Action {
    Candidate(Command),
    Viewer(ViewerRequest),
}

#[derive(Clone)]
pub(super) struct PreviewConnection {
    pub(super) grant: super::ConnectionGrant,
    pub(super) actor: Option<WeakActor>,
}

impl PreviewConnection {
    async fn ended(&self) {
        let peer_end = async {
            match &self.actor {
                Some(actor) => actor.ended().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            _ = self.grant.preview_ended() => {},
            _ = peer_end => {},
        }
    }

    fn current(&self) -> bool {
        // The auth memo may be revoked before its logout save and signal finish.
        super::ConnectionGrant::publish_preview_owners(&[(&self.grant, self.actor.as_ref())], || ())
            .is_ok()
    }
}

#[derive(Clone)]
pub(super) struct ViewerOwner {
    connection: PreviewConnection,
    scope: Arc<super::BindingScope>,
    origin: Option<PreviewOrigin>,
}

impl ViewerOwner {
    pub(super) fn new(request: &WsCommand) -> Self {
        Self {
            connection: PreviewConnection {
                grant: request.connection.clone(),
                actor: request.attachment.clone(),
            },
            scope: request.scope.clone(),
            origin: request.origin.clone(),
        }
    }

    fn current(&self) -> bool {
        self.connection.current()
    }
}

pub(in crate::runtime) struct WsCommand {
    pub(in crate::runtime) admission: std::sync::Arc<crate::runtime::lifecycle::RunSendGate>,
    pub(in crate::runtime) target: Target,
    pub(in crate::runtime) command: Action,
    pub(in crate::runtime) scope: std::sync::Arc<super::BindingScope>,
    pub(in crate::runtime) connection: super::ConnectionGrant,
    pub(in crate::runtime) attachment: Option<crate::runtime::bridge::realm::WeakActor>,
    pub(in crate::runtime) deadline: std::time::Instant,
    pub(in crate::runtime) origin: Option<PreviewOrigin>,
}

pub(super) type WsResult = crate::runtime::agents::Result<Result<Reply, Failure>>;

pub(in crate::runtime) struct HelperJob {
    pub(in crate::runtime) request: HelperRequest,
    pub(in crate::runtime) admission: Arc<RunSendGate>,
    pub(in crate::runtime) connection: super::ConnectionGrant,
    pub(in crate::runtime) attachment: Option<WeakActor>,
    pub(in crate::runtime) deadline: Instant,
    pub(in crate::runtime) managed_viewer: Option<ManagedViewer>,
}

pub(in crate::runtime) struct RemoteViewerRequest {
    pub select: managed::Select,
    pub connection: super::ConnectionGrant,
    pub actor: WeakActor,
    pub origin: PreviewOrigin,
}

#[derive(Clone)]
pub(in crate::runtime) struct ManagedViewer {
    id: Uuid,
    target: Target,
    origin: PreviewOrigin,
    owner: PreviewConnection,
    scope: Arc<super::BindingScope>,
    viewing: Arc<viewers::Assignment>,
}

impl ManagedViewer {
    pub(in crate::runtime) fn id(&self) -> Uuid {
        self.id
    }

    pub(in crate::runtime) fn description(&self) -> managed::Description {
        managed::Description {
            target: self.target,
            viewer_id: self.id,
            origin: self.origin.as_str().to_owned(),
        }
    }

    pub(in crate::runtime) fn scope(&self) -> Arc<super::BindingScope> {
        self.scope.clone()
    }

    pub(in crate::runtime) fn publish_remote<T>(
        &self,
        connection: &super::ConnectionGrant,
        actor: &WeakActor,
        effect: impl FnOnce() -> agents::Result<T>,
    ) -> agents::Result<T> {
        if !self.shares_realm(Some(actor)) || self.owner.grant.id() == connection.id() {
            return Err(agents::Failure::NotFound);
        }
        let remote = PreviewConnection {
            grant: connection.clone(),
            actor: Some(actor.clone()),
        };
        self.scope.publish_preview_pair(&self.owner, &remote, || {
            let _viewing = self
                .viewing
                .lock_current()
                .ok_or(agents::Failure::Changed)?;
            effect()
        })
    }

    fn shares_realm(&self, attachment: Option<&WeakActor>) -> bool {
        match (self.owner.actor.as_ref(), attachment) {
            (None, None) => true,
            (Some(viewer), Some(helper)) => viewer.same_realm(helper),
            _ => false,
        }
    }

    pub(in crate::runtime) fn owner(&self) -> &super::ConnectionGrant {
        &self.owner.grant
    }

    pub(in crate::runtime) fn origin(&self) -> &str {
        self.origin.as_str()
    }

    pub(in crate::runtime) fn publish<T>(
        &self,
        effect: impl FnOnce() -> agents::Result<T>,
    ) -> agents::Result<T> {
        self.scope.publish_preview_owners([&self.owner], || {
            let _viewing = self
                .viewing
                .lock_current()
                .ok_or(agents::Failure::Changed)?;
            effect()
        })
    }

    pub(in crate::runtime) async fn ended(&self) {
        tokio::select! {
            _ = self.owner.ended() => {},
            _ = self.scope.run_ended() => {},
            _ = self.viewing.ended() => {},
        }
    }
}

#[derive(Clone)]
pub(in crate::runtime) struct HelperProof {
    viewer: PreviewConnection,
    helper: PreviewConnection,
    scope: Arc<super::BindingScope>,
    assignment: Arc<viewers::Assignment>,
    deadline: Instant,
}

impl HelperProof {
    pub(in crate::runtime) fn scope(&self) -> Arc<super::BindingScope> {
        self.scope.clone()
    }

    pub(in crate::runtime) fn publish<T>(
        &self,
        effect: impl FnOnce() -> agents::Result<T>,
    ) -> agents::Result<T> {
        self.publish_lease(|| {
            if Instant::now() >= self.deadline {
                return Err(agents::Failure::Changed);
            }
            effect()
        })
    }

    pub(in crate::runtime) fn publish_lease<T>(
        &self,
        effect: impl FnOnce() -> agents::Result<T>,
    ) -> agents::Result<T> {
        self.scope
            .publish_preview_pair(&self.viewer, &self.helper, || {
                let _assignment = self
                    .assignment
                    .lock_current()
                    .ok_or(agents::Failure::Changed)?;
                effect()
            })
    }

    pub(in crate::runtime) async fn assignment_ended(&self) {
        self.assignment.ended().await;
    }

    pub(in crate::runtime) async fn ended(&self) {
        tokio::select! {
            _ = self.viewer.ended() => {},
            _ = self.helper.ended() => {},
            _ = self.scope.run_ended() => {},
            _ = self.assignment_ended() => {},
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) fn close_helper_lease_for_test(&self) {
        self.helper.grant.close_preview_lease();
    }
}

#[derive(serde::Serialize)]
#[serde(untagged)]
pub(in crate::runtime) enum HelperReply {
    Attached(Attached),
    Renewed(Lease),
}

pub(in crate::runtime) type HelperResult =
    agents::Result<Result<(HelperReply, HelperProof), Failure>>;

pub(super) struct Registry {
    management_port: u16,
    apps: Vec<App>,
    viewers: viewers::Viewers<ViewerOwner, PreviewConnection>,
    preparations: preparations::Registry,
}

impl Registry {
    pub(super) fn new(management_port: u16) -> Self {
        Self {
            management_port,
            apps: Vec::new(),
            viewers: viewers::Viewers::default(),
            preparations: preparations::Registry::default(),
        }
    }

    pub(super) fn apply(&mut self, target: Target, command: Command) -> Result<Reply, Failure> {
        match command {
            Command::Register(request) => self.register(target, request).map(Reply::App),
            Command::List => Ok(Reply::List(self.for_target(target).cloned().collect())),
            Command::Viewers => Ok(Reply::Viewers(self.viewers.list(Instant::now(), target))),
            Command::Stop(selection) => {
                let index = self.select(target, selection)?;
                let generation = new_id()?;
                self.preparations.invalidate_app(selection.id);
                let app = &mut self.apps[index];
                app.generation = generation;
                app.state = State::Stopped;
                Ok(Reply::App(app.clone()))
            }
            Command::Remove(selection) => {
                let index = self.select(target, selection)?;
                self.preparations.invalidate_app(selection.id);
                self.apps.remove(index);
                Ok(Reply::Removed(selection.id))
            }
        }
    }

    pub(super) fn apply_viewer(
        &mut self,
        owner_id: Uuid,
        owner: ViewerOwner,
        request: ViewerRequest,
    ) -> Result<Reply, Failure> {
        if request.binding.is_some() && (owner.connection.actor.is_none() || owner.origin.is_none())
        {
            return Err(Failure::NotFound);
        }
        let adoption_owner = owner
            .connection
            .actor
            .clone()
            .zip(owner.origin.clone())
            .map(|(realm, origin)| viewers::AdoptionOwner {
                realm,
                origin,
                connection: owner.connection.grant.clone(),
            });
        self.viewers
            .apply_with_realm(Instant::now(), owner_id, owner, request, adoption_owner)
            .map(Reply::Viewer)
    }

    pub(super) fn managed_viewer(
        &self,
        id: Uuid,
        owner: super::ConnectionGrant,
    ) -> agents::Result<ManagedViewer> {
        let (target, viewer, viewing) = self
            .viewers
            .owner(id, Instant::now())
            .ok_or(agents::Failure::NotFound)?;
        let origin = viewer.origin.clone().ok_or(agents::Failure::NotFound)?;
        if owner.id() != viewer.connection.grant.id() || viewer.connection.actor.is_some() {
            return Err(agents::Failure::NotFound);
        }
        let owner = PreviewConnection {
            grant: owner,
            actor: None,
        };
        viewer
            .scope
            .publish_preview_pair(&viewer.connection, &owner, || {
                let _viewing = viewing.lock_current().ok_or(agents::Failure::NotFound)?;
                Ok(ManagedViewer {
                    id,
                    target,
                    origin,
                    owner: owner.clone(),
                    scope: viewer.scope.clone(),
                    viewing: viewing.clone(),
                })
            })
    }

    pub(super) fn managed_remote_viewer(
        &self,
        request: RemoteViewerRequest,
    ) -> agents::Result<Option<ManagedViewer>> {
        let now = Instant::now();
        let Some((target, viewer, viewing)) = self.viewers.managed_owner(&request.select, now)
        else {
            return if self.viewers.adopted_before(
                &request.select,
                &request.actor,
                &request.connection,
                &request.origin,
                now,
            ) {
                Ok(None)
            } else {
                Err(agents::Failure::NotFound)
            };
        };
        let origin = viewer.origin.as_ref().ok_or(agents::Failure::NotFound)?;
        if origin != &request.origin
            || viewer.connection.grant.id() == request.connection.id()
            || !viewer.connection.grant.same_session(&request.connection)
            || !viewer
                .connection
                .actor
                .as_ref()
                .is_some_and(|actor| actor.same_realm(&request.actor))
        {
            return Err(agents::Failure::NotFound);
        }
        let caller = PreviewConnection {
            grant: request.connection,
            actor: Some(request.actor),
        };
        viewer
            .scope
            .publish_preview_pair(&viewer.connection, &caller, || {
                let _viewing = viewing.lock_current().ok_or(agents::Failure::NotFound)?;
                Ok(Some(ManagedViewer {
                    id: request.select.viewer_id,
                    target,
                    origin: origin.clone(),
                    owner: viewer.connection.clone(),
                    scope: viewer.scope.clone(),
                    viewing: viewing.clone(),
                }))
            })
    }

    pub(super) fn apply_helper(&mut self, job: HelperJob) -> HelperResult {
        let viewer_id = match job.request {
            helper::Request::Attach { viewer_id } => viewer_id,
            helper::Request::Renew(lease) => lease.viewer_id,
        };
        let now = Instant::now();
        if job.managed_viewer.is_none() && self.viewers.is_bound(viewer_id, now) {
            return Ok(Err(Failure::NotFound));
        }
        let Some((target, viewer, viewing)) = self.viewers.owner(viewer_id, now) else {
            return Ok(Err(Failure::NotFound));
        };
        let viewer = viewer.clone();
        let Some(origin) = viewer.origin.as_ref() else {
            return Ok(Err(Failure::NotFound));
        };
        if let Some(managed) = &job.managed_viewer
            && (managed.id != viewer_id
                || managed.target != target
                || &managed.origin != origin
                || !Arc::ptr_eq(&managed.viewing, viewing)
                || managed.owner.grant.id() != viewer.connection.grant.id()
                || managed.owner.grant.id() == job.connection.id()
                || !managed.owner.grant.same_session(&job.connection)
                || !managed.shares_realm(viewer.connection.actor.as_ref())
                || !managed.shares_realm(job.attachment.as_ref()))
        {
            return Ok(Err(Failure::NotFound));
        }
        let helper = PreviewConnection {
            grant: job.connection,
            actor: job.attachment,
        };
        let commit = || {
            let _admitted = job
                .admission
                .lock_open()
                .ok_or(agents::Failure::Cancelled)?;
            let now = Instant::now();
            if now >= job.deadline {
                return Err(agents::Failure::Cancelled);
            }
            Ok(self
                .viewers
                .update_helper(now, helper.grant.id(), helper.clone(), job.request))
        };
        let active = match &job.managed_viewer {
            Some(managed) => viewer
                .scope
                .publish_preview_owners([&viewer.connection, &helper, &managed.owner], commit),
            None => viewer
                .scope
                .publish_preview_pair(&viewer.connection, &helper, commit),
        };
        let active = match active {
            Ok(Ok(active)) => active,
            Ok(Err(error)) => return Ok(Err(error)),
            Err(agents::Failure::Unauthorized) => return Ok(Err(Failure::NotFound)),
            Err(error) => return Err(error),
        };
        let reply = match job.request {
            helper::Request::Attach { .. } => HelperReply::Attached(Attached {
                lease: active.lease,
                target,
                origin: origin.as_str().to_owned(),
            }),
            helper::Request::Renew(_) => HelperReply::Renewed(active.lease),
        };
        Ok(Ok((
            reply,
            HelperProof {
                viewer: viewer.connection,
                helper,
                scope: viewer.scope,
                assignment: active.assignment,
                deadline: job.deadline,
            },
        )))
    }

    pub(super) fn apply_preparation(
        &mut self,
        job: preparations::PreparationJob,
    ) -> preparations::ResultReply {
        let now = Instant::now();
        match job.request {
            PreparationRequest::Prepare(request) => {
                let app = match self.prepare_app(request.target, request.app) {
                    Ok(app) => app,
                    Err(error) => return Ok(Err(error)),
                };
                let viewer =
                    self.viewers
                        .select(now, request.target, request.viewer_id, |viewer| {
                            super::ConnectionGrant::publish_preview_owners(
                                &[
                                    (&job.connection, job.attachment.as_ref()),
                                    (&viewer.connection.grant, viewer.connection.actor.as_ref()),
                                ],
                                || (),
                            )
                            .is_ok()
                        });
                let viewer = match viewer {
                    Ok(viewer) => viewer,
                    Err(error) => return Ok(Err(error)),
                };
                let Some(current) = self.viewers.helper(now, viewer) else {
                    return Ok(Err(Failure::GatewayUnavailable));
                };
                self.preparations.prepare(&job, app, current)
            }
            PreparationRequest::Work(lease) | PreparationRequest::Active(lease) => {
                let Some(current) = self
                    .viewers
                    .helper(now, lease.viewer_id)
                    .filter(|current| current.active.lease == lease)
                else {
                    return Ok(Err(Failure::NotFound));
                };
                if matches!(job.request, PreparationRequest::Active(_)) {
                    self.preparations.active(&job, current)
                } else {
                    self.preparations.work(&job, current)
                }
            }
            PreparationRequest::Cancel { request_id } => self.preparations.cancel(&job, request_id),
        }
    }

    pub(super) fn prepare_pane_open(
        &mut self,
        target: Target,
        request: pane_open::Request,
        live: Arc<RunSendGate>,
        deadline: Instant,
    ) -> Result<preparations::PendingPaneOpen, Failure> {
        let app = self.prepare_app(target, request.app)?;
        let now = Instant::now();
        let viewer = self
            .viewers
            .select(now, target, request.viewer_id, ViewerOwner::current)?;
        let current = self
            .viewers
            .helper(now, viewer)
            .ok_or(Failure::GatewayUnavailable)?;
        self.preparations.prepare_pane(live, app, current, deadline)
    }

    fn prepare_app(&self, target: Target, selection: Selection) -> Result<App, Failure> {
        let app = &self.apps[self.select(target, selection)?];
        if app.state != State::Registered {
            return Err(Failure::NotFound);
        }
        if app.port.get() == self.management_port {
            return Err(Failure::Invalid);
        }
        Ok(app.clone())
    }

    pub(super) fn apply_offer(
        &mut self,
        job: preparations::OfferJob,
    ) -> preparations::ResultReply<sodashitsu_protocol::web_preview::offers::Reply> {
        use sodashitsu_protocol::web_preview::offers::Request;
        let viewer = match job.request {
            Request::List { viewer_id } => self
                .viewers
                .owner(viewer_id, Instant::now())
                .map(|(_, owner, _)| owner),
            _ => None,
        };
        self.preparations.offer(&job, viewer)
    }

    pub(super) fn authorize_transfer(
        &mut self,
        job: preparations::transfer::TransferJob,
    ) -> preparations::transfer::TransferResult {
        self.preparations
            .authorize_transfer(job, self.management_port)
    }

    pub(super) fn retain_viewers(&mut self, mut current: impl FnMut(Target) -> bool) {
        let now = Instant::now();
        self.viewers.retire_adoptions(now);
        self.viewers
            .retain_current(now, |target, owner| current(target) && owner.current());
        self.viewers.retain_helpers(now, PreviewConnection::current);
        self.preparations.retain(now);
    }

    pub(super) fn retain_current(&mut self, mut current: impl FnMut(Target) -> bool) {
        self.apps.retain(|app| {
            let live = current(app.target);
            if !live {
                self.preparations.invalidate_app(app.id);
            }
            live
        });
    }

    fn for_target(&self, target: Target) -> impl Iterator<Item = &App> {
        self.apps.iter().filter(move |app| app.target == target)
    }

    fn register(&mut self, target: Target, request: Registration) -> Result<App, Failure> {
        if request.port.get() == self.management_port {
            return Err(Failure::Invalid);
        }
        let index = self
            .apps
            .iter()
            .position(|app| app.target == target && app.name == request.name);
        let id = if let Some(index) = index {
            if !request.replace {
                return Err(Failure::NameExists);
            }
            self.apps[index].id
        } else {
            if self.apps.len() >= SERVER_APPS || self.for_target(target).count() >= PANE_APPS {
                return Err(Failure::Capacity);
            }
            new_id()?
        };
        let app = App {
            id,
            generation: new_id()?,
            target,
            name: request.name,
            port: request.port,
            state: State::Registered,
        };
        if let Some(index) = index {
            self.preparations.invalidate_app(app.id);
            self.apps[index] = app.clone();
        } else {
            self.apps.push(app.clone());
        }
        Ok(app)
    }

    fn select(&self, target: Target, selection: Selection) -> Result<usize, Failure> {
        let index = self
            .apps
            .iter()
            .position(|app| app.target == target && app.id == selection.id)
            .ok_or(Failure::NotFound)?;
        if self.apps[index].generation != selection.expected_generation {
            return Err(Failure::Changed);
        }
        Ok(index)
    }
}

fn new_id() -> Result<Uuid, Failure> {
    sodashitsu_domain::new_id().map_err(|_| Failure::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::web_preview::Name;
    use std::num::NonZeroU16;

    const ADMIN: u16 = 8221;

    fn target(index: u128) -> Target {
        Target {
            workspace_id: Uuid::from_u128(index),
            pane_id: Uuid::from_u128(index + 32),
            run_id: Uuid::from_u128(index + 64),
        }
    }

    fn registration(name: &str, port: u16, replace: bool) -> Command {
        Command::Register(Registration {
            name: Name::parse(name).unwrap(),
            port: NonZeroU16::new(port).unwrap(),
            replace,
        })
    }

    fn app(reply: Reply) -> App {
        let Reply::App(app) = reply else {
            panic!("expected a preview app")
        };
        app
    }

    fn listed(registry: &mut Registry, target: Target) -> Vec<App> {
        let Reply::List(apps) = registry.apply(target, Command::List).unwrap() else {
            panic!("expected registered apps")
        };
        apps
    }

    fn selection(app: &App) -> Selection {
        Selection {
            id: app.id,
            expected_generation: app.generation,
        }
    }

    #[test]
    fn preview_replace_stop_and_remove_advance_or_check_the_generation() {
        let mut registry = Registry::new(ADMIN);
        let current = target(1);
        assert_eq!(
            registry
                .apply(current, registration("admin", ADMIN, false))
                .unwrap_err(),
            Failure::Invalid,
        );
        let first = app(registry
            .apply(current, registration(" Web ", 1, false))
            .unwrap());
        assert_ne!(first.id, first.generation);
        assert_eq!(
            registry
                .apply(current, registration("Web", 2, false))
                .unwrap_err(),
            Failure::NameExists,
        );
        let lower = app(registry
            .apply(current, registration("web", 2, false))
            .unwrap());
        assert_ne!(first.id, lower.id);
        assert_eq!(
            registry
                .apply(target(2), Command::Remove(selection(&first)))
                .unwrap_err(),
            Failure::NotFound,
        );
        let replaced = app(registry
            .apply(current, registration("Web", u16::MAX, true))
            .unwrap());
        assert_eq!(first.id, replaced.id);
        assert_ne!(first.generation, replaced.generation);
        assert_eq!(replaced.port.get(), u16::MAX);
        for command in [
            Command::Stop(selection(&first)),
            Command::Remove(selection(&first)),
        ] {
            assert_eq!(
                registry.apply(current, command).unwrap_err(),
                Failure::Changed
            );
        }
        assert_eq!(
            listed(&mut registry, current),
            [replaced.clone(), lower.clone()]
        );
        let stopped = app(registry
            .apply(current, Command::Stop(selection(&replaced)))
            .unwrap());
        assert_eq!(stopped.state, State::Stopped);
        assert_ne!(stopped.generation, replaced.generation);
        let repeated = app(registry
            .apply(current, Command::Stop(selection(&stopped)))
            .unwrap());
        assert_eq!(repeated.state, State::Stopped);
        assert_ne!(repeated.generation, stopped.generation);
        let restored = app(registry
            .apply(current, registration("Web", 3, true))
            .unwrap());
        assert_eq!(restored.state, State::Registered);
        assert_eq!(restored.id, first.id);
        assert_ne!(restored.generation, repeated.generation);
        assert!(matches!(
            registry.apply(current, Command::Remove(selection(&restored))),
            Ok(Reply::Removed(id)) if id == first.id
        ));
        assert_eq!(listed(&mut registry, current), [lower]);
    }

    #[test]
    fn preview_caps_pane_and_server_independently_and_releases_only_owned_slots() {
        let mut registry = Registry::new(ADMIN);
        for index in 1..=4 {
            let pane = target(index);
            for app_index in 1..=PANE_APPS {
                let command = registration(&format!("app {app_index}"), 1, false);
                registry.apply(pane, command).unwrap();
            }
            if index == 1 {
                assert_eq!(
                    registry
                        .apply(pane, registration("ninth", 9, false))
                        .unwrap_err(),
                    Failure::Capacity,
                );
            }
        }
        let fifth = target(5);
        assert_eq!(
            registry
                .apply(fifth, registration("server overflow", 1, false))
                .unwrap_err(),
            Failure::Capacity,
        );
        let first = target(1);
        let replaced = app(registry
            .apply(first, registration("app 1", 13, true))
            .unwrap());
        let stopped = app(registry
            .apply(first, Command::Stop(selection(&replaced)))
            .unwrap());
        assert_eq!(listed(&mut registry, first).len(), PANE_APPS);
        assert_eq!(
            registry
                .apply(fifth, registration("still full", 1, false))
                .unwrap_err(),
            Failure::Capacity,
        );
        registry
            .apply(first, Command::Remove(selection(&stopped)))
            .unwrap();
        registry
            .apply(fifth, registration("reused spot", 1, false))
            .unwrap();
        assert_eq!(listed(&mut registry, first).len(), 7);
        let retired = target(2);
        registry.retain_current(|app| app != retired);
        assert!(listed(&mut registry, retired).is_empty());
        assert_eq!(listed(&mut registry, target(3)).len(), PANE_APPS);
        assert_eq!(listed(&mut registry, fifth).len(), 1);
    }
}
