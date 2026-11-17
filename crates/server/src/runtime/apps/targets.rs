//! Resolve canonical identifiers against the complete current domain before
//! selecting a binding. A colliding prefix is never rescued by filtering a key.
use super::*;
use sodashitsu_apps::{CallTarget, ExtensionKey, IdPrefix, Selector, SelectorKind};
use sodashitsu_domain::{
    AppBinding, Pane, PaneContent, SessionDocument, Tab, ViewBinding, Workspace,
};
pub(super) struct Binding<'a> {
    pub workspace: &'a Workspace,
    pub tab: &'a Tab,
    pub pane: &'a Pane,
    pub main: Option<&'a AppBinding>,
    pub view: Option<&'a ViewBinding>,
}
impl Binding<'_> {
    pub fn instance(&self) -> Id {
        Id::from_uuid(
            self.main
                .map_or_else(|| self.view.expect("validated binding").id, |v| v.id),
        )
        .expect("validated current UUID")
    }
    pub fn key(&self) -> &str {
        self.main.map_or_else(
            || self.view.expect("validated binding").extension_key.as_str(),
            |v| v.extension_key.as_str(),
        )
    }
    pub fn scope(&self) -> sodashitsu_extension_host::controller::model::Workspace {
        sodashitsu_extension_host::controller::model::Workspace {
            id: self.workspace.id.to_string(),
            cwd: self.workspace.cwd.clone(),
            project_dir: self.workspace.project_dir.clone(),
        }
    }
    pub fn target(&self, run: Id, version: Id) -> Result<CallTarget> {
        CallTarget::from_value(serde_json::json!({"workspace_id":self.workspace.id,"tab_id":self.tab.id,"pane_id":self.pane.id,"instance_id":self.instance(),"extension_key":self.key(),"run_id":run,"registration_version":version})).map_err(|_|Error::Internal)
    }
    pub fn permitted(&self, context: &RunContext) -> Result<()> {
        if self.key() != context.app_declarations().key() {
            return Err(Error::Conflict);
        }
        let project = self.workspace.project_dir.is_some();
        if self.main.is_some() {
            if catalog::main_reason(context, project).is_some() {
                return Err(Error::Conflict);
            }
        } else if let Some(view) = self.view {
            if catalog::view_reason(context, view, project).is_some() {
                return Err(Error::Conflict);
            }
        } else {
            return Err(Error::Internal);
        }
        Ok(())
    }
    pub fn matches(&self, target: &CallTarget) -> bool {
        self.workspace.id == target.workspace_id().as_uuid()
            && self.tab.id == target.tab_id().as_uuid()
            && self.pane.id == target.pane_id().as_uuid()
            && self.instance() == target.instance_id()
            && self.key() == target.extension_key().as_str()
    }
}
fn bindings(document: &SessionDocument) -> Result<Vec<Binding<'_>>> {
    let mut all = Vec::new();
    for workspace in &document.snapshot().workspaces {
        for tab in &workspace.tabs {
            for pane in &tab.panes {
                if let PaneContent::App { binding } = &pane.content {
                    all.push(Binding {
                        workspace,
                        tab,
                        pane,
                        main: Some(binding),
                        view: None,
                    });
                }
            }
            for view in &tab.views {
                let pane = tab
                    .panes
                    .iter()
                    .find(|p| p.id == view.pane_id)
                    .ok_or(Error::Internal)?;
                all.push(Binding {
                    workspace,
                    tab,
                    pane,
                    main: None,
                    view: Some(view),
                });
            }
        }
    }
    Ok(all)
}
fn unique(prefix: &IdPrefix, ids: impl Iterator<Item = uuid::Uuid>) -> Result<uuid::Uuid> {
    let mut ids = ids.filter(|id| Id::from_uuid(*id).is_ok_and(|id| prefix.matches(id)));
    let first = ids.next().ok_or(Error::NotFound)?;
    if ids.next().is_some() {
        return Err(Error::Conflict);
    }
    Ok(first)
}
pub(super) fn resolve<'a>(
    document: &'a SessionDocument,
    key: &ExtensionKey,
    selector: &Selector,
) -> Result<Binding<'a>> {
    let s = document.snapshot();
    let all = bindings(document)?;
    let id = match selector.kind() {
        SelectorKind::Workspace => unique(selector.id(), s.workspaces.iter().map(|w| w.id))?,
        SelectorKind::Tab => unique(
            selector.id(),
            s.workspaces.iter().flat_map(|w| &w.tabs).map(|t| t.id),
        )?,
        SelectorKind::Pane => unique(
            selector.id(),
            s.workspaces
                .iter()
                .flat_map(|w| &w.tabs)
                .flat_map(|t| &t.panes)
                .map(|p| p.id),
        )?,
        SelectorKind::Instance => {
            unique(selector.id(), all.iter().map(|b| b.instance().as_uuid()))?
        }
    };
    let instance = selector
        .instance_id()
        .map(|prefix| unique(prefix, all.iter().map(|b| b.instance().as_uuid())))
        .transpose()?;
    let mut found = all.into_iter().filter(|b| {
        b.key() == key.as_str()
            && instance.is_none_or(|id| b.instance().as_uuid() == id)
            && match selector.kind() {
                SelectorKind::Workspace => b.workspace.id == id,
                SelectorKind::Tab => b.tab.id == id,
                SelectorKind::Pane => b.pane.id == id,
                SelectorKind::Instance => b.instance().as_uuid() == id,
            }
    });
    let first = found.next().ok_or(Error::NotFound)?;
    if found.next().is_some() {
        return Err(Error::Conflict);
    }
    Ok(first)
}
pub(super) fn fixed<'a>(document: &'a SessionDocument, target: &CallTarget) -> Result<Binding<'a>> {
    bindings(document)?
        .into_iter()
        .find(|b| b.matches(target))
        .ok_or(Error::Conflict)
}
#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_domain::{AppBinding, Snapshot};
    #[test]
    fn prefix_ambiguity_is_checked_before_extension_key_filtering_and_instance_selection_is_exact()
    {
        let mut first = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        first.id = uuid::Uuid::parse_str("aaaa0000-1111-4111-8111-111111111111").unwrap();
        let instance = sodashitsu_domain::new_id().unwrap();
        first.tabs[0].panes[0].content = PaneContent::App {
            binding: AppBinding {
                id: instance,
                extension_key: "user:one".into(),
            },
        };
        let mut second = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        second.id = uuid::Uuid::parse_str("aaaa1111-1111-4111-8111-111111111111").unwrap();
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces = vec![first, second];
        let document = SessionDocument::new(snapshot).unwrap();
        let key = ExtensionKey::parse("user:one").unwrap();
        let ambiguous = resolve(
            &document,
            &key,
            &Selector::from_value(
                serde_json::json!({"kind":"workspace","id":"aaaa","instance_id":null}),
            )
            .unwrap(),
        );
        assert!(matches!(ambiguous, Err(Error::Conflict)));
        let selector = Selector::from_value(
            serde_json::json!({"kind":"instance","id":instance,"instance_id":null}),
        )
        .unwrap();
        let found = resolve(&document, &key, &selector).unwrap();
        assert_eq!(found.instance().as_uuid(), instance);
        assert!(matches!(
            resolve(
                &document,
                &ExtensionKey::parse("user:other").unwrap(),
                &selector
            ),
            Err(Error::NotFound)
        ));
    }
}
/// Current association and availability values, never a delivery capability.
pub(in crate::runtime) struct FaceBinding {
    pub instance: Id,
    pub available: bool,
}
/// Current values only. Actual Authority and Source guards remain mandatory.
#[derive(Clone, PartialEq, Eq)]
pub(in crate::runtime) struct ArtifactBinding {
    pub workspace: uuid::Uuid,
    pub tab: uuid::Uuid,
    pub pane: uuid::Uuid,
    pub instance: uuid::Uuid,
    pub project: String,
}
pub(in crate::runtime) fn artifact_binding(
    document: &SessionDocument,
    context: &RunContext,
    pane: uuid::Uuid,
    instance: uuid::Uuid,
) -> Result<ArtifactBinding> {
    let binding = bindings(document)?
        .into_iter()
        .find(|binding| binding.pane.id == pane && binding.instance().as_uuid() == instance)
        .ok_or(Error::NotFound)?;
    binding.permitted(context)?;
    Ok(ArtifactBinding {
        workspace: binding.workspace.id,
        tab: binding.tab.id,
        pane,
        instance,
        project: binding
            .workspace
            .project_dir
            .clone()
            .ok_or(Error::NotFound)?,
    })
}
/// This performs no Registry lookup; callers hold their own current Source guard.
pub(in crate::runtime) fn face_binding(
    document: &SessionDocument,
    context: &RunContext,
    pane: uuid::Uuid,
    name: &str,
) -> Option<FaceBinding> {
    for workspace in &document.snapshot().workspaces {
        for tab in &workspace.tabs {
            let Some(pane) = tab.panes.iter().find(|p| p.id == pane) else {
                continue;
            };
            if let sodashitsu_domain::PaneContent::App { binding } = &pane.content
                && binding.extension_key == context.app_declarations().key()
                && let Some(main) = context.app_declarations().main_view()
                && (name == main.display || main.mobile_display.as_deref() == Some(name))
            {
                let bound = Binding {
                    workspace,
                    tab,
                    pane,
                    main: Some(binding),
                    view: None,
                };
                return Some(FaceBinding {
                    instance: bound.instance(),
                    available: bound.permitted(context).is_ok(),
                });
            }
            for view in &tab.views {
                if view.pane_id == pane.id
                    && view.extension_key == context.app_declarations().key()
                    && view.display_name() == name
                {
                    let bound = Binding {
                        workspace,
                        tab,
                        pane,
                        main: None,
                        view: Some(view),
                    };
                    return Some(FaceBinding {
                        instance: bound.instance(),
                        available: bound.permitted(context).is_ok(),
                    });
                }
            }
            return None;
        }
    }
    None
}
