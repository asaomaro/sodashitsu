use super::*;
#[cfg(target_os = "linux")]
use crate::runtime::panes::{
    CompletionScope, GraphDeliveryProof, GraphEndpoint, GraphSelection, GraphWrite, PinnedActor,
    PromptScope, SupervisionWrite,
};
use crate::{
    auth::{AuthService, Secret},
    runtime::{
        caller::CallerGrant,
        lifecycle::{Clients, Status},
        panes::Source,
        storage::StateFiles,
    },
};
#[cfg(target_os = "linux")]
use sodashitsu_agent_observation::ReadinessIdentity;
use sodashitsu_agent_observation::Request;
use sodashitsu_domain::{PaneContent, SessionDocument};
use std::sync::Arc;
#[cfg(target_os = "linux")]
use std::sync::{Mutex, Weak};
#[cfg(target_os = "linux")]
use uuid::Uuid;

#[cfg(target_os = "linux")]
type ForkInput = Arc<Mutex<Option<(Uuid, PinnedActor)>>>;

/// This native runtime's actual auth/source/resources, never deserialized from a request.
pub(in crate::runtime) struct Context {
    auth: AuthService,
    pub(super) clients: Arc<Clients>,
    source: Source,
    pub(super) resources: Arc<Resources>,
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) names: super::Names,
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) quota: crate::runtime::agent_usage::accounts::ClaudeStore,
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) cursor_children: crate::runtime::agent_usage::cursor_children::Inbox,
}
#[derive(Clone)]
enum TargetAuthority {
    #[cfg(target_os = "linux")]
    AutoSummary,
    #[cfg(target_os = "linux")]
    NoticeJob,
    Session {
        caller: CallerGrant,
        held: bool,
    },
    #[cfg(target_os = "linux")]
    ForkRead(ForkReader),
    #[cfg(target_os = "linux")]
    Scheduled(Arc<PromptScope>),
    #[cfg(target_os = "linux")]
    Completion(Arc<CompletionScope>),
    #[cfg(target_os = "linux")]
    Graph(GraphSelection),
    #[cfg(target_os = "linux")]
    GraphInput(Arc<GraphWrite>, GraphEndpoint),
    #[cfg(target_os = "linux")]
    GraphDeliveryProof(Arc<GraphDeliveryProof>),
    #[cfg(target_os = "linux")]
    SupervisionInput(Arc<SupervisionWrite>),
}

#[cfg(target_os = "linux")]
#[derive(Clone)]
pub(in crate::runtime) struct ForkReader {
    context: Weak<Context>,
    owner: crate::auth::Verifier,
    actor: Option<crate::runtime::bridge::realm::WeakActor>,
    request: Request,
    identity: Arc<Mutex<ReadinessIdentity>>,
    input: Option<ForkInput>,
}

#[cfg(target_os = "linux")]
impl ForkReader {
    pub(in crate::runtime) fn input_actor(&self, agent: Uuid) -> Option<PinnedActor> {
        self.input
            .as_ref()?
            .lock()
            .ok()?
            .as_ref()
            .filter(|(id, actor)| *id == agent && std::time::Instant::now() < actor.expires)
            .map(|(_, actor)| actor.clone())
    }
    pub(in crate::runtime) fn has_input(&self, agent: Uuid) -> bool {
        self.input
            .as_ref()
            .and_then(|input| input.lock().ok())
            .is_some_and(|input| {
                input.as_ref().is_some_and(|(id, actor)| {
                    *id == agent && std::time::Instant::now() < actor.expires
                })
            })
    }

    pub(in crate::runtime) fn take_input(
        &self,
        agent: Uuid,
    ) -> Option<crate::runtime::panes::PinnedActor> {
        self.input
            .as_ref()?
            .lock()
            .ok()?
            .take()
            .filter(|(id, _)| *id == agent)
            .map(|(_, actor)| actor)
    }

    pub(in crate::runtime) fn release_input(&mut self) {
        self.input = None;
    }
}

impl Context {
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn pause_after_sample_for_test(
        &self,
    ) -> (Arc<super::tests::Gate>, std::sync::mpsc::Sender<()>) {
        let (gate, release) = super::tests::Gate::new();
        self.resources.after_sample_gate(gate.clone());
        (gate, release)
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn pause_next_read_for_test(
        &self,
    ) -> (Arc<super::tests::Gate>, std::sync::mpsc::Sender<()>) {
        self.resources.pause_next_read()
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn physical_reads_for_test(&self) -> usize {
        self.resources.reads()
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn pause_next_adoption_for_test(&self) -> Arc<super::AdoptionGate> {
        let gate = super::AdoptionGate::new();
        assert!(
            self.resources
                .adoption
                .lock()
                .unwrap()
                .replace(gate.clone())
                .is_none()
        );
        gate
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn pause_completion_adoption_for_test(
        &self,
    ) -> Arc<super::AdoptionGate> {
        let gate = super::AdoptionGate::new();
        assert!(
            self.resources
                .completion_adoption
                .lock()
                .unwrap()
                .replace(gate.clone())
                .is_none()
        );
        gate
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) async fn before_completion_adoption_for_test(&self) {
        let gate = self.resources.completion_adoption.lock().unwrap().take();
        if let Some(gate) = gate {
            gate.wait().await;
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn pause_next_image_check_for_test(
        &self,
    ) -> (Arc<super::tests::Gate>, std::sync::mpsc::Sender<()>) {
        let (gate, release) = super::tests::Gate::new();
        assert!(
            self.resources
                .confirm_before_lookup
                .lock()
                .unwrap()
                .replace(gate.clone())
                .is_none()
        );
        (gate, release)
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn confirm_image(
        &self,
        image: sodashitsu_pty::ProcessImage,
        deadline: std::time::Instant,
    ) -> Option<std::time::Instant> {
        self.resources.confirm_image(image, deadline).await
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn confirm_completion_image(
        &self,
        image: sodashitsu_pty::ProcessImage,
        deadline: std::time::Instant,
    ) -> Option<std::time::Instant> {
        self.resources.confirm_image_once(image, deadline).await
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn completion_image_status(
        &self,
        image: sodashitsu_pty::ProcessImage,
        deadline: std::time::Instant,
    ) -> Result<Option<std::time::Instant>> {
        self.resources
            .completion_image_status(image, deadline)
            .await
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn confirm_images(
        &self,
        images: [sodashitsu_pty::ProcessImage; 2],
        deadline: std::time::Instant,
    ) -> Option<std::time::Instant> {
        self.resources.confirm_images(images, deadline).await
    }

    pub(in crate::runtime) fn stop(&self) {
        self.resources.stop();
    }
    pub(in crate::runtime) async fn shutdown(&self) -> Result<()> {
        self.resources.shutdown().await
    }
    pub(in crate::runtime) fn new(
        auth: AuthService,
        clients: Arc<Clients>,
        source: Source,
        files: Arc<StateFiles>,
    ) -> Result<Arc<Self>> {
        let resources = Resources::new(files, clients.clone())?;
        Ok(Arc::new(Self {
            auth,
            clients,
            source,
            resources,
            #[cfg(target_os = "linux")]
            names: super::Names::default(),
            #[cfg(target_os = "linux")]
            quota: crate::runtime::agent_usage::accounts::ClaudeStore::default(),
            #[cfg(target_os = "linux")]
            cursor_children: crate::runtime::agent_usage::cursor_children::Inbox::default(),
        }))
    }
    pub(in crate::runtime) fn caller(&self, secret: Secret) -> Result<CallerGrant> {
        if self.resources.stopping() {
            return Err(Failure::Cancelled);
        }
        CallerGrant::new(self.auth.clone(), self.clients.clone(), secret).map_err(runtime)
    }
    fn check(&self, caller: &CallerGrant, held: bool) -> Result<()> {
        if self.resources.stopping() || self.clients.status() != Status::Running {
            return Err(Failure::Cancelled);
        }
        if !caller.belongs_to(&self.clients) {
            return Err(Failure::Unauthorized);
        }
        if held {
            return if !caller.session().is_bridge()
                && self.auth.session_owner_current(&caller.owner())
            {
                Ok(())
            } else {
                Err(Failure::Unauthorized)
            };
        }
        caller.check().map_err(runtime)?;
        if !self.auth.verify_session(Some(&caller.session())) {
            return Err(Failure::Unauthorized);
        }
        Ok(())
    }
    /// A Source target only: the Hub and actual owner must still prove run activity.
    pub(in crate::runtime) fn bind(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: Request,
    ) -> Result<Target> {
        self.bind_with(
            TargetAuthority::Session {
                caller,
                held: false,
            },
            request,
        )
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn bind_display(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: Request,
        grant: crate::runtime::lifecycle::ConnectionGrant,
        scope: Weak<()>,
    ) -> Result<Target> {
        caller.check_connection(&grant).map_err(runtime)?;
        if !grant.is_normal_for(&self.clients) || scope.upgrade().is_none() {
            return Err(Failure::Unauthorized);
        }
        let mut target = self.bind(caller, request)?;
        target.display_grant = Some((grant, scope));
        Ok(target)
    }

    /// Read-only ordinary observation with an image pin for notification proof.
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn bind_notice_observation(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: Request,
    ) -> Result<Target> {
        if caller.session().is_bridge() {
            return Err(Failure::Unauthorized);
        }
        let mut target = self.bind(caller, request)?;
        target.notice_image = true;
        Ok(target)
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn bind_held(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: Request,
    ) -> Result<Target> {
        self.bind_with(TargetAuthority::Session { caller, held: true }, request)
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn fork_reader(
        self: &Arc<Self>,
        secret: &Secret,
        request: Request,
        actor: Option<&crate::runtime::bridge::realm::Actor>,
    ) -> Result<ForkReader> {
        let attachment = match (secret.is_bridge(), actor) {
            (false, None) => None,
            (true, Some(actor))
                if actor.role() == sodashitsu_machines::control::Role::TerminalClient
                    && actor.current()
                    && actor.downgrade().owns_terminal_session(secret) =>
            {
                Some(actor.downgrade())
            }
            _ => return Err(Failure::Unauthorized),
        };
        let owner = crate::auth::verifier(secret);
        self.check_fork_owner(&owner)?;
        Ok(ForkReader {
            context: Arc::downgrade(self),
            owner,
            actor: attachment,
            request,
            identity: Arc::default(),
            input: None,
        })
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn fork_input_reader(
        self: &Arc<Self>,
        secret: &Secret,
        request: Request,
        actor: Option<&crate::runtime::bridge::realm::Actor>,
    ) -> Result<ForkReader> {
        let mut reader = self.fork_reader(secret, request, actor)?;
        reader.input = Some(Arc::default());
        Ok(reader)
    }

    #[cfg(target_os = "linux")]
    fn check_fork_owner(&self, owner: &crate::auth::Verifier) -> Result<()> {
        if self.resources.stopping() || self.clients.status() != Status::Running {
            return Err(Failure::Cancelled);
        }
        self.auth
            .session_owner_current(owner)
            .then_some(())
            .ok_or(Failure::Unauthorized)
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn bind_fork_read(
        self: &Arc<Self>,
        reader: &ForkReader,
    ) -> Result<Target> {
        if !reader.context.ptr_eq(&Arc::downgrade(self)) {
            return Err(Failure::Unauthorized);
        }
        self.bind_with(TargetAuthority::ForkRead(reader.clone()), reader.request)
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn bind_scheduled(
        self: &Arc<Self>,
        scope: Arc<PromptScope>,
        request: Request,
    ) -> Result<Target> {
        self.bind_with(TargetAuthority::Scheduled(scope), request)
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn bind_graph_observation(
        self: &Arc<Self>,
        selection: GraphSelection,
    ) -> Result<Target> {
        let request = selection.request();
        self.bind_with(TargetAuthority::Graph(selection), request)
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn bind_graph_input(
        self: &Arc<Self>,
        scope: Arc<GraphWrite>,
        endpoint: GraphEndpoint,
    ) -> Result<Target> {
        if !scope.is_for(self) {
            return Err(Failure::Unauthorized);
        }
        let request = scope.request(endpoint);
        self.bind_with(TargetAuthority::GraphInput(scope, endpoint), request)
    }

    /// One fresh input-image capture for one graph delivery attempt.
    /// The caller must independently fence its mixed/remote delivery authority.
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn bind_graph_delivery_proof(
        self: &Arc<Self>,
        selection: GraphSelection,
        agent: Uuid,
        kind: Option<sodashitsu_agent_observation::Kind>,
        cause: Option<sodashitsu_domain::graph_links::trigger::Cause>,
        deadline: std::time::Instant,
    ) -> Result<(Target, Arc<GraphDeliveryProof>)> {
        if std::time::Instant::now() >= deadline {
            return Err(Failure::Changed);
        }
        let request = selection.request();
        let proof = Arc::new(GraphDeliveryProof::new(
            selection, agent, kind, cause, deadline,
        ));
        let target = self.bind_with(TargetAuthority::GraphDeliveryProof(proof.clone()), request)?;
        Ok((target, proof))
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn bind_supervision_input(
        self: &Arc<Self>,
        scope: Arc<SupervisionWrite>,
    ) -> Result<Target> {
        if !scope.is_for(self) {
            return Err(Failure::Unauthorized);
        }
        let request = scope.request();
        self.bind_with(TargetAuthority::SupervisionInput(scope), request)
    }

    fn bind_with(self: &Arc<Self>, authority: TargetAuthority, request: Request) -> Result<Target> {
        if let TargetAuthority::Session { caller, held } = &authority {
            self.check(caller, *held)?;
        }
        let (document, epoch) = self
            .source
            .workspace_version(request.workspace_id())
            .map_err(runtime)?;
        let content = pane(&document, request)?.clone();
        let target = Target {
            context: self.clone(),
            authority,
            request,
            epoch,
            content,
            #[cfg(target_os = "linux")]
            notice_image: false,
            #[cfg(target_os = "linux")]
            display_grant: None,
        };
        target.check()?;
        Ok(target)
    }
    pub(in crate::runtime) fn admit(self: &Arc<Self>, target: Target) -> Result<Admission> {
        if !target.is_for(self) {
            return Err(Failure::Unauthorized);
        }
        target.check()?;
        let lease = self.resources.reserve(target.is_graph_observation())?;
        Ok(Admission::new(target, lease))
    }
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn bind_completion(
        self: &Arc<Self>,
        scope: Arc<CompletionScope>,
        request: Request,
    ) -> Result<Target> {
        self.bind_with(TargetAuthority::Completion(scope), request)
    }

    /// Issued only by the Hub after a verified completed turn. This target is
    /// read-only and must be coupled to the current run and report generation.
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn bind_auto_summary(
        self: &Arc<Self>,
        request: Request,
    ) -> Result<Target> {
        self.bind_with(TargetAuthority::AutoSummary, request)
    }
}
#[derive(Clone)]
pub(in crate::runtime) struct Target {
    context: Arc<Context>,
    authority: TargetAuthority,
    request: Request,
    epoch: u64,
    content: PaneContent,
    #[cfg(target_os = "linux")]
    notice_image: bool,
    #[cfg(target_os = "linux")]
    display_grant: Option<(crate::runtime::lifecycle::ConnectionGrant, Weak<()>)>,
}
impl Target {
    /// Retain only the exact selection and original workspace snapshot; this
    /// read-only target is not a renewed delivery/input proof.
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn retain_graph_selection(&self) -> Result<Self> {
        let TargetAuthority::GraphDeliveryProof(proof) = &self.authority else {
            return Err(Failure::Unauthorized);
        };
        self.with_current(|| {
            let mut retained = self.clone();
            retained.authority = TargetAuthority::Graph(proof.selection().clone());
            Ok(retained)
        })
    }
    /// Only for an already authenticated notification job. Its independent
    /// owner must additionally hold the report and notice gates.
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn detach_notice_job(&self) -> Self {
        let mut target = self.clone();
        target.authority = TargetAuthority::NoticeJob;
        target
    }
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn notice_workspace_ended(&self) {
        let mut changes = self.context.source.changed();
        loop {
            if self.with_current(|| Ok(())).is_err() {
                return;
            }
            if changes.changed().await.is_err() {
                return;
            }
        }
    }
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn is_local_session(&self) -> bool {
        matches!(&self.authority, TargetAuthority::Session { caller, .. }
            if !caller.session().is_bridge())
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn is_terminal_session(
        &self,
        actor: &crate::runtime::bridge::realm::Actor,
    ) -> bool {
        use sodashitsu_machines::control::Role;
        actor.role() == Role::TerminalClient
            && matches!(&self.authority, TargetAuthority::Session { caller, held: false }
                if actor.secret().is_some_and(|secret| caller.owner() == crate::auth::verifier(&secret)))
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) async fn before_adoption(&self) {
        let gate = self.context.resources.adoption.lock().unwrap().take();
        if let Some(gate) = gate {
            gate.wait().await;
        }
    }
    #[cfg(target_os = "linux")]
    pub(super) fn for_input(&self) -> bool {
        match &self.authority {
            TargetAuthority::Session { held, .. } => *held,
            TargetAuthority::Scheduled(_)
            | TargetAuthority::GraphInput(..)
            | TargetAuthority::GraphDeliveryProof(_)
            | TargetAuthority::SupervisionInput(_) => true,
            TargetAuthority::ForkRead(reader) => reader.input.is_some(),
            TargetAuthority::Graph(_)
            | TargetAuthority::Completion(_)
            | TargetAuthority::AutoSummary
            | TargetAuthority::NoticeJob => false,
        }
    }
    #[cfg(target_os = "linux")]
    pub(super) fn needs_image(&self) -> bool {
        self.notice_image
            || (self.names_observation() && self.context.names.has_run(self.request))
            || self.for_input()
            || matches!(self.authority, TargetAuthority::Completion(_))
    }
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn names_observation(&self) -> bool {
        self.display_grant.is_none()
            && (matches!(&self.authority, TargetAuthority::Session { caller, .. } if !caller.session().is_bridge())
                || matches!(&self.authority, TargetAuthority::Graph(_)))
    }
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn names(&self) -> &super::Names {
        &self.context.names
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn completion(&self) -> Option<&Arc<CompletionScope>> {
        match &self.authority {
            TargetAuthority::Completion(scope) => Some(scope),
            _ => None,
        }
    }

    pub(in crate::runtime) fn is_fork_read(&self) -> bool {
        #[cfg(target_os = "linux")]
        if matches!(&self.authority, TargetAuthority::ForkRead(_)) {
            return true;
        }
        false
    }
    pub(in crate::runtime) fn is_completion(&self) -> bool {
        #[cfg(target_os = "linux")]
        if matches!(&self.authority, TargetAuthority::Completion(_)) {
            return true;
        }
        false
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn fork_read_identity(&self) -> Option<&Mutex<ReadinessIdentity>> {
        match &self.authority {
            TargetAuthority::ForkRead(reader) => Some(&reader.identity),
            _ => None,
        }
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn fork_input_record(
        &self,
    ) -> Option<&Mutex<Option<(Uuid, crate::runtime::panes::PinnedActor)>>> {
        match &self.authority {
            TargetAuthority::ForkRead(reader) => reader.input.as_deref(),
            _ => None,
        }
    }

    pub(in crate::runtime) fn is_graph_observation(&self) -> bool {
        match &self.authority {
            #[cfg(target_os = "linux")]
            TargetAuthority::Graph(_) => true,
            _ => false,
        }
    }

    pub(in crate::runtime) fn is_graph_input(&self) -> bool {
        match &self.authority {
            #[cfg(target_os = "linux")]
            TargetAuthority::GraphInput(..)
            | TargetAuthority::GraphDeliveryProof(_)
            | TargetAuthority::SupervisionInput(_) => true,
            _ => false,
        }
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn graph_input_scope(
        &self,
    ) -> Option<(&Arc<GraphWrite>, GraphEndpoint)> {
        match &self.authority {
            TargetAuthority::GraphInput(scope, endpoint) => Some((scope, *endpoint)),
            _ => None,
        }
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn graph_delivery_proof(&self) -> Option<&Arc<GraphDeliveryProof>> {
        match &self.authority {
            TargetAuthority::GraphDeliveryProof(proof) => Some(proof),
            _ => None,
        }
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn graph_owner_selection(&self) -> Option<&GraphSelection> {
        match &self.authority {
            TargetAuthority::GraphInput(scope, endpoint) => scope.selection(*endpoint),
            TargetAuthority::GraphDeliveryProof(proof) => Some(proof.selection()),
            TargetAuthority::SupervisionInput(scope) => scope.selection(),
            _ => self.graph_selection(),
        }
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn graph_scope_lost(&self) -> bool {
        self.graph_selection().is_some_and(|scope| !scope.current())
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn graph_selection(&self) -> Option<&GraphSelection> {
        match &self.authority {
            TargetAuthority::Graph(scope) => Some(scope),
            _ => None,
        }
    }

    pub(in crate::runtime) fn request(&self) -> Request {
        self.request
    }
    pub(in crate::runtime) fn is_for(&self, context: &Arc<Context>) -> bool {
        Arc::ptr_eq(&self.context, context)
    }
    pub(in crate::runtime) fn check(&self) -> Result<()> {
        self.with_current(|| Ok(()))
    }
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn workspace_epoch(&self) -> u64 {
        self.epoch
    }
    pub(in crate::runtime) fn check_snapshot(&self, document: &SessionDocument) -> Result<()> {
        if pane(document, self.request)? == &self.content {
            Ok(())
        } else {
            Err(Failure::Changed)
        }
    }
    /// Small final validation/publication only. No process IO, await, or large/raw-material Drop.
    pub(in crate::runtime) fn with_current<T>(
        &self,
        operation: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        #[cfg(target_os = "linux")]
        if let TargetAuthority::GraphInput(scope, _) = &self.authority {
            if self.context.resources.stopping() {
                return Err(Failure::Cancelled);
            }
            return scope.with_current(operation).ok_or(Failure::Changed)?;
        }
        #[cfg(target_os = "linux")]
        if let TargetAuthority::SupervisionInput(scope) = &self.authority {
            if self.context.resources.stopping() {
                return Err(Failure::Cancelled);
            }
            return scope.with_current(operation).ok_or(Failure::Changed)?;
        }
        #[cfg(target_os = "linux")]
        if matches!(
            self.authority,
            TargetAuthority::Scheduled(_)
                | TargetAuthority::Graph(_)
                | TargetAuthority::GraphDeliveryProof(_)
                | TargetAuthority::Completion(_)
                | TargetAuthority::AutoSummary
                | TargetAuthority::NoticeJob
        ) {
            if self.context.resources.stopping() {
                return Err(Failure::Cancelled);
            }
            return self
                .context
                .source
                .observe_workspace(self.request.workspace_id(), self.epoch, |document| {
                    self.check_snapshot(document)?;
                    if let TargetAuthority::Completion(scope) = &self.authority {
                        scope.with_current(operation).ok_or(Failure::Changed)?
                    } else {
                        self.check_authority()?;
                        operation()
                    }
                })
                .map_err(runtime)?;
        }
        self.check_authority()?;
        let (document, epoch) = self
            .context
            .source
            .workspace_version(self.request.workspace_id())
            .map_err(runtime)?;
        if epoch != self.epoch {
            return Err(Failure::Changed);
        }
        self.check_snapshot(&document)?;
        #[cfg(target_os = "linux")]
        if let Some((grant, scope)) = &self.display_grant {
            let _scope = scope.upgrade().ok_or(Failure::Cancelled)?;
            return self
                .context
                .source
                .with_current(&document, || grant.publish(operation).map_err(runtime)?)
                .map_err(runtime)?;
        }
        self.context
            .source
            .with_current(&document, || {
                self.check_authority()?;
                operation()
            })
            .map_err(runtime)?
    }

    /// Checked prompt only: pass the already guarded document to the final fence.
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn with_prompt_document<T>(
        &self,
        operation: impl FnOnce(&SessionDocument) -> Result<T>,
    ) -> Result<T> {
        if !matches!(self.authority, TargetAuthority::Session { .. })
            || self.display_grant.is_some()
        {
            return Err(Failure::Unauthorized);
        }
        self.check_authority()?;
        let (document, epoch) = self
            .context
            .source
            .workspace_version(self.request.workspace_id())
            .map_err(runtime)?;
        if epoch != self.epoch {
            return Err(Failure::Changed);
        }
        self.check_snapshot(&document)?;
        self.context
            .source
            .with_current(&document, || {
                self.check_authority()?;
                operation(&document)
            })
            .map_err(runtime)?
    }

    /// Preview is bound to the actual pane/run in native Source and to two WS
    /// leases. Project configuration does not change either of those owners.
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn with_preview_snapshot<T>(
        &self,
        operation: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.context
            .source
            .with_current_document(|document| {
                if self.context.resources.stopping() {
                    return Err(Failure::Cancelled);
                }
                self.check_snapshot(document)?;
                operation()
            })
            .map_err(runtime)?
    }

    fn check_authority(&self) -> Result<()> {
        match &self.authority {
            #[cfg(target_os = "linux")]
            TargetAuthority::NoticeJob => (!self.context.resources.stopping())
                .then_some(())
                .ok_or(Failure::Cancelled),
            TargetAuthority::Session { caller, held } => self.context.check(caller, *held),
            #[cfg(target_os = "linux")]
            TargetAuthority::ForkRead(reader) => {
                if reader.actor.as_ref().is_some_and(|actor| !actor.current()) {
                    return Err(Failure::Unauthorized);
                }
                self.context.check_fork_owner(&reader.owner)
            }
            #[cfg(target_os = "linux")]
            TargetAuthority::Graph(scope) => scope.current().then_some(()).ok_or(Failure::Changed),
            #[cfg(target_os = "linux")]
            TargetAuthority::GraphDeliveryProof(proof) => {
                proof.current().then_some(()).ok_or(Failure::Changed)
            }
            #[cfg(target_os = "linux")]
            TargetAuthority::GraphInput(..) | TargetAuthority::SupervisionInput(_) => {
                Err(Failure::Unauthorized)
            }
            #[cfg(target_os = "linux")]
            TargetAuthority::Scheduled(scope) => {
                // Snapshot checks may already hold Source. The scheduling
                // proof checks only its own gates here.
                scope
                    .allows_scheduled_observation(&self.context.clients, self.request, self.epoch)
                    .then_some(())
                    .ok_or(Failure::Unauthorized)
            }
            #[cfg(target_os = "linux")]
            TargetAuthority::Completion(scope) => scope.with_current(|| ()).ok_or(Failure::Changed),
            #[cfg(target_os = "linux")]
            TargetAuthority::AutoSummary => (self.context.clients.status() == Status::Running)
                .then_some(())
                .ok_or(Failure::Cancelled),
        }
    }
}
fn pane(document: &SessionDocument, request: Request) -> Result<&PaneContent> {
    let workspace = document
        .snapshot()
        .workspaces
        .iter()
        .find(|w| w.id == request.workspace_id())
        .ok_or(Failure::NotFound)?;
    let pane = workspace
        .tabs
        .iter()
        .flat_map(|t| &t.panes)
        .find(|p| p.id == request.pane_id())
        .ok_or(Failure::NotFound)?;
    if pane.content.terminal().is_none() {
        return Err(Failure::NotFound);
    }
    Ok(&pane.content)
}
