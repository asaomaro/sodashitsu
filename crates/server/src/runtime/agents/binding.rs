use super::*;
use crate::{
    auth::{AuthService, Secret},
    runtime::{
        caller::CallerGrant,
        lifecycle::{Clients, Status},
        panes::Source,
        storage::StateFiles,
    },
};
use sodashitsu_agent_observation::Request;
use sodashitsu_domain::{PaneContent, SessionDocument};
use std::sync::Arc;

/// This native runtime's actual auth/source/resources, never deserialized from a request.
pub(in crate::runtime) struct Context {
    auth: AuthService,
    pub(super) clients: Arc<Clients>,
    source: Source,
    pub(super) resources: Arc<Resources>,
}
impl Context {
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn physical_reads_for_test(&self) -> usize {
        self.resources.reads()
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn confirm_image(
        &self,
        image: sodashitsu_pty::ProcessImage,
        deadline: std::time::Instant,
    ) -> Option<std::time::Instant> {
        self.resources.confirm_image(image, deadline).await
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
        self.bind_with(caller, request, false)
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn bind_held(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: Request,
    ) -> Result<Target> {
        self.bind_with(caller, request, true)
    }

    fn bind_with(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: Request,
        held: bool,
    ) -> Result<Target> {
        self.check(&caller, held)?;
        let (document, epoch) = self
            .source
            .workspace_version(request.workspace_id())
            .map_err(runtime)?;
        let content = pane(&document, request)?.clone();
        let target = Target {
            context: self.clone(),
            caller,
            request,
            held,
            epoch,
            content,
        };
        target.check()?;
        Ok(target)
    }
    pub(in crate::runtime) fn admit(self: &Arc<Self>, target: Target) -> Result<Admission> {
        if !target.is_for(self) {
            return Err(Failure::Unauthorized);
        }
        target.check()?;
        let lease = self.resources.reserve()?;
        Ok(Admission::new(target, lease))
    }
}
#[derive(Clone)]
pub(in crate::runtime) struct Target {
    context: Arc<Context>,
    caller: CallerGrant,
    request: Request,
    held: bool,
    epoch: u64,
    content: PaneContent,
}
impl Target {
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn is_local_session(&self) -> bool {
        !self.caller.session().is_bridge()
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
        self.held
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
        self.context.check(&self.caller, self.held)?;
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
                self.context.check(&self.caller, self.held)?;
                operation()
            })
            .map_err(runtime)?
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
