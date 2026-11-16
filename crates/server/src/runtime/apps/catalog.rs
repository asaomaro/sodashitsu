use super::*;
use crate::runtime::lifecycle::ConnectionGrant;
use serde_json::{Value, json};
use sodashitsu_domain::{PaneContent, ViewBinding, ViewPlacement, ViewTarget};
use sodashitsu_extension_host::{
    controller::model::{Authority, Workspace},
    registration::{Placement, Target},
};
fn placement(value: ViewPlacement) -> Placement {
    match value {
        ViewPlacement::Left => Placement::Left,
        ViewPlacement::Right => Placement::Right,
        ViewPlacement::Top => Placement::Top,
        ViewPlacement::Bottom => Placement::Bottom,
        ViewPlacement::Float => Placement::Float,
        ViewPlacement::BandTop => Placement::BandTop,
        ViewPlacement::BandBottom => Placement::BandBottom,
    }
}
fn target(value: ViewTarget) -> Target {
    match value {
        ViewTarget::Tab => Target::Tab,
        ViewTarget::Pane => Target::Pane,
    }
}
pub(super) fn main_reason(context: &RunContext, project: bool) -> Option<&'static str> {
    let Some(main) = context.app_declarations().main_view() else {
        return Some("declaration_missing");
    };
    if main.requires_project && !project {
        Some("project_required")
    } else {
        None
    }
}
pub(super) fn view_reason(
    context: &RunContext,
    view: &ViewBinding,
    project: bool,
) -> Option<&'static str> {
    let Some(declared) = context
        .app_declarations()
        .views()
        .iter()
        .find(|v| v.id == view.view_id)
    else {
        return Some("declaration_missing");
    };
    if declared.requires_project && !project {
        Some("project_required")
    } else if !declared.targets.contains(&target(view.target)) {
        Some("target_not_supported")
    } else if !declared.placements.contains(&placement(view.placement)) {
        Some("placement_not_supported")
    } else {
        None
    }
}
impl Broker {
    pub(in crate::runtime) fn catalog(
        &self,
        caller: &CallerGrant,
        grant: &ConnectionGrant,
        workspace: Id,
    ) -> Result<Value> {
        caller.check_connection(grant)?;
        self.prune()?;
        let (document, revision) = self.source.current_with_revision()?;
        let w = document
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == workspace.as_uuid())
            .ok_or(Error::NotFound)?;
        let anchor = w
            .tabs
            .first()
            .and_then(|t| t.panes.first())
            .ok_or(Error::Internal)?
            .id
            .to_string();
        let expected = Workspace {
            id: w.id.to_string(),
            cwd: w.cwd.clone(),
            project_dir: w.project_dir.clone(),
        };
        let (generation, all) = {
            let state = self.state.lock().map_err(|_| Error::Internal)?;
            (
                state.generation,
                state.contexts.values().cloned().collect::<Vec<_>>(),
            )
        };
        // Candidate probes are read-only. Re-enter one common Registry guard for
        // the final snapshot, then Document, then Model. Never invert this order.
        let scoped: Vec<_> = all
            .iter()
            .filter(|c| {
                c.authority
                    .with_pane_binding(&anchor, &expected, None, || ())
                    .is_ok()
            })
            .cloned()
            .collect();
        let bindings: Vec<_> = scoped
            .iter()
            .map(|c| (&c.authority, anchor.as_str(), &expected))
            .collect();
        #[cfg(test)]
        {
            let pause = self.catalog_pause.lock().unwrap().take();
            if let Some(pause) = pause {
                let _ = pause.entered.send(());
                let _ = pause.release.recv();
            }
        }
        let epoch = Authority::with_pane_bindings(&bindings, || {
            self.source.with_version(&document, revision, || {
                caller.check_connection(grant)?;
                let state = self.state.lock().map_err(|_| Error::Internal)?;
                if state.generation != generation {
                    return Err(Error::Conflict);
                }
                Ok(state.epoch)
            })
        })
        .map_err(|_| Error::Conflict)???;
        // Immutable declaration/document snapshots can be projected outside all
        // authority locks. Their selection references must be checked on commit.
        let project = w.project_dir.is_some();
        let candidates:Vec<_>=scoped.iter().map(|c|{
            let decl=c.app_declarations();
            let reason=main_reason(c,project);
            let main=decl.main_view().map(|main|json!({"declaration":main,"available":reason.is_none(),"reason":reason}));
            let views:Vec<_>=decl.views().iter().map(|v|{
                let reason=(v.requires_project&&!project).then_some("project_required");
                json!({"declaration":v,"available":reason.is_none(),"reason":reason})
            }).collect();
            json!({"selection":{"extension_key":decl.key(),"run_id":c.authority.run_id().as_str(),"digest":decl.digest().to_hex()},"extension_id":c.id,"scope":match c.scope {sodashitsu_extension_host::registration::Scope::User=>"user",sodashitsu_extension_host::registration::Scope::Project=>"project"},"main":main,"views":views})
        }).collect();
        let mut instances = Vec::new();
        for tab in &w.tabs {
            for pane in &tab.panes {
                if let PaneContent::App { binding } = &pane.content {
                    let context = scoped
                        .iter()
                        .find(|c| c.app_declarations().key() == binding.extension_key);
                    let main = context.and_then(|c| c.app_declarations().main_view());
                    let reason = context.map_or(Some("not_running_or_out_of_scope"), |c| {
                        main_reason(c, project)
                    });
                    instances.push(json!({"instance_id":binding.id,"workspace_id":w.id,"tab_id":tab.id,"pane_id":pane.id,"kind":"main","extension_key":binding.extension_key,"run_id":context.map(|c|c.authority.run_id().as_str()),"active":reason.is_none(),"reason":reason,"display_name":main.map(|m|m.display.as_str()),"main":main,"view":null}));
                }
            }
            for view in &tab.views {
                let context = scoped
                    .iter()
                    .find(|c| c.app_declarations().key() == view.extension_key);
                let reason = context.map_or(Some("not_running_or_out_of_scope"), |c| {
                    view_reason(c, view, project)
                });
                let declared = context.and_then(|c| {
                    c.app_declarations()
                        .views()
                        .iter()
                        .find(|v| v.id == view.view_id)
                });
                instances.push(json!({"instance_id":view.id,"workspace_id":w.id,"tab_id":tab.id,"pane_id":view.pane_id,"kind":"view","extension_key":view.extension_key,"run_id":context.map(|c|c.authority.run_id().as_str()),"active":reason.is_none(),"reason":reason,"display_name":view.display_name(),"main":null,"view":declared}));
            }
        }
        let value = json!({"epoch":epoch,"workspace_id":workspace,"source_revision":revision,"candidates":candidates,"instances":instances});
        catalog_bytes(&value)?;
        Ok(value)
    }
}

pub(super) fn catalog_bytes(value: &Value) -> Result<usize> {
    use std::io::Write;
    struct Count(usize);
    impl Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > sodashitsu_apps::limits::CATALOG_BYTES - self.0 {
                return Err(std::io::Error::other("catalog budget"));
            }
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    serde_json::to_writer(&mut count, value).map_err(|_| Error::Busy)?;
    Ok(count.0)
}
