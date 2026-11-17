use super::*;
use sodashitsu_extension_host::controller::model::Workspace;
#[derive(Clone)]
pub(super) struct Target {
    pub context: RunContext,
    pub binding: super::super::apps::InstanceBinding,
    source_version: u64,
    script_version: sodashitsu_display::Id,
}
impl Target {
    pub fn run(&self) -> &str {
        self.context.authority.run_id().as_str()
    }
}
impl Broker {
    fn with_binding<T>(
        &self,
        context: &RunContext,
        pane: Id,
        instance: Id,
        operation: impl FnOnce(&mut State, Target) -> Result<T>,
    ) -> Result<T> {
        let (expected, source_version) = self.source.instance_version(instance.as_uuid())?;
        let binding = super::super::apps::instance_binding(
            &expected,
            context,
            pane.as_uuid(),
            instance.as_uuid(),
        )?;
        let workspace = expected
            .snapshot()
            .workspaces
            .iter()
            .find(|v| v.id == binding.workspace)
            .ok_or(Error::NotFound)?;
        let scope = Workspace {
            id: workspace.id.to_string(),
            cwd: workspace.cwd.clone(),
            project_dir: workspace.project_dir.clone(),
        };
        context
            .authority
            .with_pane_binding(&pane.to_string(), &scope, Some(Allow::ScriptHtml), || {
                self.source.with_current(&expected, || {
                    self.displays.with_script_enabled(|script_version| {
                        if self.clients.status() != Status::Running {
                            return Err(Error::Closed);
                        }
                        let mut state = self.state.lock().map_err(|_| Error::Internal)?;
                        if state.closed {
                            return Err(Error::Closed);
                        }
                        operation(
                            &mut state,
                            Target {
                                context: context.clone(),
                                binding,
                                source_version,
                                script_version,
                            },
                        )
                    })
                })?
            })
            .map_err(|_| Error::Unauthorized)?
    }
    pub(super) fn with_target<T>(
        &self,
        target: &Target,
        operation: impl FnOnce(&mut State) -> Result<T>,
    ) -> Result<T> {
        let pane = Id::parse(&target.binding.pane.to_string()).map_err(|_| Error::Internal)?;
        let instance =
            Id::parse(&target.binding.instance.to_string()).map_err(|_| Error::Internal)?;
        self.with_binding(&target.context, pane, instance, |state, current| {
            if current.binding != target.binding
                || current.source_version != target.source_version
                || current.script_version != target.script_version
            {
                return Err(Error::NotFound);
            }
            operation(state)
        })
    }
    pub(super) fn target(&self, context: &RunContext, input: &Open) -> Result<Target> {
        self.with_binding(
            context,
            input.pane_id(),
            input.instance_id(),
            |_, target| Ok(target),
        )
    }
}
