//! UI mutations enter the real single Hub owner. A token contains actual grants
//! and a weak broker reference; parsing a request is never admission.
use super::{
    journal::{Completion, Domain, Effect, Intent, Reservation, Status as Progress},
    *,
};
use crate::runtime::{
    lifecycle::ConnectionGrant,
    panes::{AppHandle, AppReport},
};
use serde_json::{Value, json};
use sodashitsu_apps::{ConfigChange, ConfigRequest, JsonText, Selection};
use sodashitsu_domain::{AppEdit, Change, Edit, EditError, PaneContent, SessionDocument};
use sodashitsu_extension_host::{
    controller::model::{Authority, Workspace},
    registration,
};
use std::sync::Weak;
pub(in crate::runtime) struct AppJob {
    broker: Weak<Broker>,
    caller: CallerGrant,
    grant: ConnectionGrant,
    request: ConfigRequest,
}
fn error_code(e: Error) -> &'static str {
    match e {
        Error::Unauthorized => "unauthorized",
        Error::Conflict => "conflict",
        Error::NotFound => "not_found",
        Error::Busy => "busy",
        Error::Closed => "closed",
        Error::InvalidInput => "invalid_input",
        Error::ShutdownIncomplete => "cleanup_incomplete",
        Error::Persistence => "persistence_failed",
        _ => "unavailable",
    }
}
fn plan_error(e: EditError) -> Error {
    match e {
        EditError::InvalidInput => Error::InvalidInput,
        EditError::Conflict => Error::Conflict,
        EditError::NotFound => Error::NotFound,
        EditError::Limit => Error::Busy,
        EditError::Entropy => Error::Internal,
    }
}
impl Broker {
    pub(in crate::runtime) fn bind_controller(
        &self,
        link: sodashitsu_extension_host::controller::ControllerLink,
    ) -> Result<()> {
        self.link.set(link).map_err(|_| Error::Conflict)
    }
    pub(in crate::runtime) fn bind(&self, hub: AppHandle) -> Result<()> {
        self.hub.set(hub).map_err(|_| Error::Conflict)
    }
    pub(in crate::runtime) fn change(
        self: &Arc<Self>,
        caller: CallerGrant,
        grant: ConnectionGrant,
        request: ConfigRequest,
    ) -> Result<Value> {
        caller.check_connection(&grant)?;
        let intent = Intent::Config(request.clone());
        if let Some(value) = self.journal.known(&caller, &intent)? {
            return Ok(value);
        }
        let permit = self.hub.get().ok_or(Error::Unavailable)?.reserve()?;
        let id = request.operation_id();
        let secret = caller.session();
        match self.journal.reserve(caller.clone(), intent, None)? {
            Reservation::Known(value) => Ok(value),
            Reservation::New(actual) => {
                debug_assert_eq!(actual, id);
                permit.submit(
                    secret,
                    AppJob {
                        broker: Arc::downgrade(self),
                        caller: caller.clone(),
                        grant,
                        request,
                    },
                );
                self.journal.get(&caller, id, Domain::Config)
            }
        }
    }
    pub(in crate::runtime) fn config_operation(
        &self,
        caller: &CallerGrant,
        grant: &ConnectionGrant,
        id: Id,
    ) -> Result<Value> {
        caller.check_connection(grant)?;
        self.journal.get(caller, id, Domain::Config)
    }
}
struct Choice {
    workspace: Workspace,
    anchor: String,
    selection: Option<Selection>,
    edit: Planned,
}
enum Planned {
    App(AppEdit),
    Ordinary(Edit),
}
const BUILTIN_WORKSPACE: &str = "builtin:workspace";
fn builtin_view(id: &str, placement: sodashitsu_domain::ViewPlacement) -> bool {
    use sodashitsu_domain::ViewPlacement::*;
    match id {
        "files" => matches!(placement, Left | Right | Float | BandTop | BandBottom),
        "file" => matches!(
            placement,
            Left | Right | Bottom | Float | BandTop | BandBottom
        ),
        "git-graph" => matches!(placement, Bottom | Right | Float | BandTop | BandBottom),
        "git-diff" => matches!(placement, Right | Bottom | Float | BandTop | BandBottom),
        _ => false,
    }
}
fn choice(
    document: &SessionDocument,
    change: &ConfigChange,
    worker: Option<(String, String)>,
) -> Result<Choice> {
    let s = document.snapshot();
    let workspace = |id: Id| {
        s.workspaces
            .iter()
            .find(|w| w.id == id.as_uuid())
            .ok_or(Error::NotFound)
    };
    let tab = |id: Id| {
        s.workspaces
            .iter()
            .find_map(|w| w.tabs.iter().find(|t| t.id == id.as_uuid()).map(|t| (w, t)))
            .ok_or(Error::NotFound)
    };
    let pane = |id: Id| {
        s.workspaces
            .iter()
            .find_map(|w| {
                w.tabs.iter().find_map(|t| {
                    t.panes
                        .iter()
                        .find(|p| p.id == id.as_uuid())
                        .map(|p| (w, t, p))
                })
            })
            .ok_or(Error::NotFound)
    };
    let view = |id: Id| {
        s.workspaces
            .iter()
            .find_map(|w| {
                w.tabs.iter().find_map(|t| {
                    t.views
                        .iter()
                        .find(|v| v.id == id.as_uuid())
                        .map(|v| (w, t, v))
                })
            })
            .ok_or(Error::NotFound)
    };
    let (w, anchor, selection, edit) = match change {
        ConfigChange::CreateBuiltin {
            workspace_id,
            label,
        } => {
            let w = workspace(*workspace_id)?;
            if w.project_dir.is_none() {
                return Err(Error::Conflict);
            }
            let (cwd, shell) = worker.ok_or(Error::Unavailable)?;
            (
                w,
                w.tabs[0].panes[0].id,
                None,
                Planned::App(AppEdit::Create {
                    workspace_id: w.id,
                    extension_key: BUILTIN_WORKSPACE.into(),
                    label: label.clone(),
                    cwd,
                    shell,
                }),
            )
        }
        ConfigChange::AddBuiltinView {
            tab_id,
            pane_id,
            view_id,
            placement,
        } => {
            let (w, t) = tab(*tab_id)?;
            if !t.panes.iter().any(|p| p.id == pane_id.as_uuid()) {
                return Err(Error::NotFound);
            }
            if w.project_dir.is_none() || !builtin_view(view_id, *placement) {
                return Err(Error::Conflict);
            }
            (
                w,
                pane_id.as_uuid(),
                None,
                Planned::App(AppEdit::AddView {
                    tab_id: t.id,
                    pane_id: pane_id.as_uuid(),
                    extension_key: BUILTIN_WORKSPACE.into(),
                    view_id: view_id.clone(),
                    target: sodashitsu_domain::ViewTarget::Tab,
                    placement: *placement,
                }),
            )
        }
        ConfigChange::MoveBuiltinView {
            instance_id,
            placement,
        } => {
            let (w, _, v) = view(*instance_id)?;
            if v.extension_key != BUILTIN_WORKSPACE
                || v.target != sodashitsu_domain::ViewTarget::Tab
                || w.project_dir.is_none()
                || !builtin_view(&v.view_id, *placement)
            {
                return Err(Error::Conflict);
            }
            (
                w,
                v.pane_id,
                None,
                Planned::App(AppEdit::MoveView {
                    instance_id: v.id,
                    placement: *placement,
                }),
            )
        }
        ConfigChange::Create {
            workspace_id,
            label,
            selection,
        } => {
            let w = workspace(*workspace_id)?;
            let (cwd, shell) = worker.ok_or(Error::Unavailable)?;
            (
                w,
                w.tabs[0].panes[0].id,
                Some(selection.clone()),
                Planned::App(AppEdit::Create {
                    workspace_id: w.id,
                    extension_key: selection.extension_key().as_str().into(),
                    label: label.clone(),
                    cwd,
                    shell,
                }),
            )
        }
        ConfigChange::SetPerspective {
            tab_id,
            perspective,
        } => {
            let (w, t) = tab(*tab_id)?;
            let mut apps = t
                .panes
                .iter()
                .filter(|p| matches!(p.content, PaneContent::App { .. }));
            let app = apps.next().ok_or(Error::NotFound)?;
            if apps.next().is_some() {
                return Err(Error::Conflict);
            }
            (
                w,
                app.id,
                None,
                Planned::App(AppEdit::SetPerspective {
                    tab_id: t.id,
                    perspective: *perspective,
                }),
            )
        }
        ConfigChange::AddView {
            tab_id,
            pane_id,
            view_id,
            target,
            placement,
            selection,
        } => {
            let (w, t) = tab(*tab_id)?;
            if !t.panes.iter().any(|p| p.id == pane_id.as_uuid()) {
                return Err(Error::NotFound);
            }
            (
                w,
                pane_id.as_uuid(),
                Some(selection.clone()),
                Planned::App(AppEdit::AddView {
                    tab_id: t.id,
                    pane_id: pane_id.as_uuid(),
                    extension_key: selection.extension_key().as_str().into(),
                    view_id: view_id.clone(),
                    target: *target,
                    placement: *placement,
                }),
            )
        }
        ConfigChange::MoveView {
            instance_id,
            placement,
            selection,
        } => {
            let (w, _, v) = view(*instance_id)?;
            if v.extension_key != selection.extension_key().as_str() {
                return Err(Error::Conflict);
            }
            (
                w,
                v.pane_id,
                Some(selection.clone()),
                Planned::App(AppEdit::MoveView {
                    instance_id: v.id,
                    placement: *placement,
                }),
            )
        }
        ConfigChange::RemoveView { instance_id } => {
            let (w, _, v) = view(*instance_id)?;
            (
                w,
                v.pane_id,
                None,
                Planned::App(AppEdit::RemoveView { instance_id: v.id }),
            )
        }
        ConfigChange::SetProject {
            workspace_id,
            project_dir,
        } => {
            let w = workspace(*workspace_id)?;
            (
                w,
                w.tabs[0].panes[0].id,
                None,
                Planned::App(AppEdit::SetProject {
                    workspace_id: w.id,
                    project_dir: project_dir.clone(),
                }),
            )
        }
        ConfigChange::ClosePane { pane_id } => {
            let (w, t, p) = pane(*pane_id)?;
            let last_app_worker = t.app_perspective.is_some()
                && p.content.terminal().is_some()
                && t.panes
                    .iter()
                    .filter(|p| p.content.terminal().is_some())
                    .count()
                    == 1;
            if !matches!(p.content, PaneContent::App { .. })
                && !t.views.iter().any(|v| v.pane_id == p.id)
                && !last_app_worker
            {
                return Err(Error::InvalidInput);
            }
            (
                w,
                p.id,
                None,
                Planned::Ordinary(Edit::ClosePane { pane_id: p.id }),
            )
        }
        ConfigChange::CloseTab { tab_id } => {
            let (w, t) = tab(*tab_id)?;
            if t.views.is_empty()
                && !t
                    .panes
                    .iter()
                    .any(|p| matches!(p.content, PaneContent::App { .. }))
            {
                return Err(Error::InvalidInput);
            }
            (
                w,
                t.panes[0].id,
                None,
                Planned::Ordinary(Edit::CloseTab {
                    tab_id: t.id,
                    expected_pane_ids: Some(t.panes.iter().map(|p| p.id).collect()),
                }),
            )
        }
    };
    Ok(Choice {
        workspace: Workspace {
            id: w.id.to_string(),
            cwd: w.cwd.clone(),
            project_dir: w.project_dir.clone(),
        },
        anchor: anchor.to_string(),
        selection,
        edit,
    })
}
fn declaration(
    context: &RunContext,
    change: &ConfigChange,
    document: &SessionDocument,
    project: bool,
) -> Result<()> {
    let decl = context.app_declarations();
    match change {
        ConfigChange::Create { .. } => {
            if catalog::main_reason(context, project).is_some() {
                return Err(Error::Conflict);
            }
        }
        ConfigChange::AddView {
            view_id,
            target,
            placement,
            ..
        } => check_view(context, view_id, *target, *placement, project)?,
        ConfigChange::MoveView {
            instance_id,
            placement,
            ..
        } => {
            let v = document
                .snapshot()
                .workspaces
                .iter()
                .flat_map(|w| &w.tabs)
                .flat_map(|t| &t.views)
                .find(|v| v.id == instance_id.as_uuid())
                .ok_or(Error::NotFound)?;
            check_view(context, &v.view_id, v.target, *placement, project)?;
        }
        _ => return Err(Error::Internal),
    }
    if decl.key() != context.authority.key() {
        return Err(Error::Unauthorized);
    }
    Ok(())
}
fn check_view(
    context: &RunContext,
    id: &str,
    target: sodashitsu_domain::ViewTarget,
    placement: sodashitsu_domain::ViewPlacement,
    project: bool,
) -> Result<()> {
    let Some(v) = context
        .app_declarations()
        .views()
        .iter()
        .find(|v| v.id == id)
    else {
        return Err(Error::Conflict);
    };
    let target = match target {
        sodashitsu_domain::ViewTarget::Tab => registration::Target::Tab,
        sodashitsu_domain::ViewTarget::Pane => registration::Target::Pane,
    };
    let placement = match placement {
        sodashitsu_domain::ViewPlacement::Left => registration::Placement::Left,
        sodashitsu_domain::ViewPlacement::Right => registration::Placement::Right,
        sodashitsu_domain::ViewPlacement::Top => registration::Placement::Top,
        sodashitsu_domain::ViewPlacement::Bottom => registration::Placement::Bottom,
        sodashitsu_domain::ViewPlacement::Float => registration::Placement::Float,
        sodashitsu_domain::ViewPlacement::BandTop => registration::Placement::BandTop,
        sodashitsu_domain::ViewPlacement::BandBottom => registration::Placement::BandBottom,
    };
    if v.requires_project && !project
        || !v.targets.contains(&target)
        || !v.placements.contains(&placement)
    {
        return Err(Error::Conflict);
    }
    Ok(())
}
impl AppJob {
    pub(in crate::runtime) fn create_workspace(&self) -> Option<uuid::Uuid> {
        match self.request.change() {
            ConfigChange::Create { workspace_id, .. }
            | ConfigChange::CreateBuiltin { workspace_id, .. } => Some(workspace_id.as_uuid()),
            _ => None,
        }
    }
    #[cfg(test)]
    pub(in crate::runtime) async fn before_select(&self) {
        let gate = self
            .broker
            .upgrade()
            .and_then(|b| b.control_pause.lock().unwrap().take());
        if let Some((entered, release)) = gate {
            let _ = entered.send(());
            let _ = release.await;
        }
    }

    pub(in crate::runtime) fn select(
        &self,
        document: &Arc<SessionDocument>,
        revision: u64,
        now: u64,
        worker: Option<(String, String)>,
    ) -> Result<Change> {
        let broker = self.broker.upgrade().ok_or(Error::Closed)?;
        if self.request.expected_revision().get() != revision {
            return Err(Error::Conflict);
        }
        let choice = choice(document, self.request.change(), worker)?;
        let (generation, context) = {
            let state = broker.state.lock().map_err(|_| Error::Internal)?;
            (
                state.generation,
                choice
                    .selection
                    .as_ref()
                    .and_then(|s| state.contexts.get(&s.run_id()).cloned()),
            )
        };
        if let Some(selection) = &choice.selection {
            let c = context.as_ref().ok_or(Error::Conflict)?;
            if c.app_declarations().key() != selection.extension_key().as_str()
                || c.app_declarations().digest().to_hex() != selection.digest()
            {
                return Err(Error::Conflict);
            }
            declaration(
                c,
                self.request.change(),
                document,
                choice.workspace.project_dir.is_some(),
            )?;
        }
        let bindings: Vec<_> = context
            .iter()
            .map(|c| (&c.authority, choice.anchor.as_str(), &choice.workspace))
            .collect();
        Authority::with_pane_bindings(&bindings, || {
            broker.source.with_version(document, revision, || {
                self.caller.check_connection(&self.grant)?;
                let state = broker.state.lock().map_err(|_| Error::Internal)?;
                if state.generation != generation {
                    return Err(Error::Conflict);
                }
                let change = match choice.edit {
                    Planned::App(edit) => document.plan_app(edit, now),
                    Planned::Ordinary(edit) => document.plan(edit, now),
                }
                .map_err(plan_error)?;
                broker.journal.begin_config(self.request.operation_id())?;
                Ok(change)
            })
        })
        .map_err(|_| Error::Conflict)??
    }
    pub(in crate::runtime) fn reject(&self, error: Error) -> Result<Value> {
        self.complete(AppReport {
            result: Err(error),
            effect: sodashitsu_persist::TargetEffect::None,
            cleanup_incomplete: false,
            published: false,
        })
    }
    pub(in crate::runtime) fn complete(&self, report: AppReport) -> Result<Value> {
        let broker = self.broker.upgrade().ok_or(Error::Closed)?;
        let id = self.request.operation_id();
        let effect = match report.effect {
            sodashitsu_persist::TargetEffect::None => Effect::None,
            sodashitsu_persist::TargetEffect::Replaced => Effect::Applied,
            sodashitsu_persist::TargetEffect::Unknown => Effect::Unknown,
        };
        let error = report.result.as_ref().err().copied();
        let status = if error.is_none() {
            Progress::Succeeded
        } else if effect == Effect::None {
            Progress::Rejected
        } else {
            Progress::Uncertain
        };
        let result = json!({"outcome":report.result.ok(),"published":report.published,"source_revision":if report.published{broker.source.current_with_revision().ok().map(|(_,r)|r)}else{None}});
        let completion = Completion {
            status,
            effect,
            error: error.map(error_code),
            result_json: Some(JsonText::result(&result).map_err(|_| Error::Internal)?),
            author_error: None,
            cleanup_incomplete: report.cleanup_incomplete,
        };
        match broker.journal.finish(id, completion) {
            Ok(()) | Err(Error::Conflict) => {}
            Err(error) => return Err(error),
        };
        broker.journal.get(&self.caller, id, Domain::Config)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
