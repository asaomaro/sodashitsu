use super::*;
use sodashitsu_extension_host::controller::model::Workspace;
#[derive(Clone)]
pub(super) struct Target {
    pub context: Arc<RunContext>,
    pub binding: super::super::apps::InstanceBinding,
    version: u64,
}
impl Target {
    pub fn run(&self) -> &str {
        self.context.authority.run_id().as_str()
    }
    pub fn same(&self, other: &Self) -> bool {
        self.run() == other.run() && self.binding == other.binding && self.version == other.version
    }
}
impl Broker {
    fn with_binding<T>(
        &self,
        context: Arc<RunContext>,
        input: &sodashitsu_tasks::Target,
        operation: impl FnOnce(&mut Records, Target) -> Result<T>,
    ) -> Result<T> {
        let (document, version) = self
            .source
            .instance_version(input.instance_id().as_uuid())?;
        let binding = super::super::apps::instance_binding(
            &document,
            &context,
            input.pane_id().as_uuid(),
            input.instance_id().as_uuid(),
        )
        .map_err(|error| {
            if error == Error::Internal {
                error
            } else {
                Error::NotFound
            }
        })?;
        let workspace = document
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == binding.workspace)
            .ok_or(Error::NotFound)?;
        let scope = Workspace {
            id: workspace.id.to_string(),
            cwd: workspace.cwd.clone(),
            project_dir: workspace.project_dir.clone(),
        };
        #[cfg(all(test, target_os = "linux"))]
        {
            let pause = {
                let mut pause = self.guard_pause.lock().unwrap();
                if pause
                    .as_ref()
                    .is_some_and(|pause| pause.thread == std::thread::current().id())
                {
                    pause.take()
                } else {
                    None
                }
            };
            if let Some(pause) = pause {
                let _ = pause.entered.send(());
                let _ = pause.release.recv();
            }
        }
        context
            .authority
            .with_pane_binding(
                &input.pane_id().to_string(),
                &scope,
                Some(Allow::AgentStart),
                || {
                    self.source
                        .with_current(&document, || {
                            if self.clients.status() != Status::Running {
                                return Err(Error::Closed);
                            }
                            let mut records = self.records.lock().map_err(|_| Error::Internal)?;
                            if records.closed {
                                return Err(Error::Closed);
                            }
                            operation(
                                &mut records,
                                Target {
                                    context: context.clone(),
                                    binding,
                                    version,
                                },
                            )
                        })
                        .map_err(|error| match error {
                            Error::Conflict => Error::Busy,
                            Error::Internal => Error::Internal,
                            _ => Error::NotFound,
                        })?
                },
            )
            .map_err(|_| Error::Unauthorized)?
    }
    pub(super) fn with_target<T>(
        &self,
        target: &Target,
        operation: impl FnOnce(&mut Records) -> Result<T>,
    ) -> Result<T> {
        let input = sodashitsu_tasks::Target::new(
            Id::parse(&target.binding.pane.to_string()).map_err(|_| Error::Internal)?,
            Id::parse(&target.binding.instance.to_string()).map_err(|_| Error::Internal)?,
        );
        self.with_binding(target.context.clone(), &input, |records, current| {
            if current.binding != target.binding || current.version != target.version {
                return Err(Error::NotFound);
            }
            operation(records)
        })
    }
    pub(super) fn select(
        &self,
        context: &RunContext,
        input: &sodashitsu_tasks::Target,
    ) -> Result<Target> {
        self.with_binding(Arc::new(context.clone()), input, |_, target| Ok(target))
    }
    pub(super) fn record_target(&self, context: &RunContext, id: Uuid) -> Result<Target> {
        let records = self.records.lock().map_err(|_| Error::Internal)?;
        let record = records.values.get(&id).ok_or(Error::NotFound)?;
        if record.target.run() != context.authority.run_id().as_str()
            || record.expires <= self.now()
        {
            return Err(Error::NotFound);
        }
        Ok(record.target.clone())
    }
    pub(super) fn with_record<T>(
        &self,
        context: &RunContext,
        id: Uuid,
        operation: impl FnOnce(&mut Record) -> Result<T>,
    ) -> Result<T> {
        let target = self.record_target(context, id)?;
        self.with_target(&target, |records| {
            let record = records.values.get_mut(&id).ok_or(Error::NotFound)?;
            if record.expires <= self.now() {
                return Err(Error::NotFound);
            }
            operation(record)
        })
    }
}
