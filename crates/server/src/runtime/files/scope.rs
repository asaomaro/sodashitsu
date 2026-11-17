use super::*;
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Binding {
    pub workspace: uuid::Uuid,
    pub epoch: u64,
    pub project: String,
}
#[derive(Clone)]
pub(super) enum Bound {
    Project(Binding),
    Scope(Arc<Scope>),
}
impl Bound {
    pub fn binding(&self) -> &Binding {
        match self {
            Self::Project(b) => b,
            Self::Scope(s) => &s.binding,
        }
    }
}
impl Broker {
    pub(super) fn binding(&self, caller: &CallerGrant, workspace: uuid::Uuid) -> Result<Binding> {
        self.check(caller)?;
        let (document, epoch) = self.source.workspace_version(workspace).map_err(runtime)?;
        let project = document
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == workspace)
            .and_then(|w| w.project_dir.clone())
            .ok_or(Failure::Stale)?;
        let binding = Binding {
            workspace,
            epoch,
            project,
        };
        self.source
            .with_current(&document, || {
                self.check(caller)?;
                Ok(binding)
            })
            .map_err(runtime)?
    }
    pub(super) fn with_binding<T>(
        &self,
        caller: &CallerGrant,
        binding: &Binding,
        operation: impl FnOnce(&mut Records) -> Result<T>,
    ) -> Result<T> {
        let (document, epoch) = self
            .source
            .workspace_version(binding.workspace)
            .map_err(|e| {
                if e == super::super::Error::NotFound {
                    Failure::Stale
                } else {
                    runtime(e)
                }
            })?;
        if epoch != binding.epoch
            || !document.snapshot().workspaces.iter().any(|w| {
                w.id == binding.workspace
                    && w.project_dir.as_deref() == Some(binding.project.as_str())
            })
        {
            return Err(Failure::Stale);
        }
        self.source
            .with_current(&document, || {
                self.check(caller)?;
                let mut records = self.records.lock().map_err(|_| Failure::Internal)?;
                if records.closed {
                    return Err(Failure::Cancelled);
                }
                operation(&mut records)
            })
            .map_err(runtime)?
    }
    pub(super) fn with_target<T>(
        &self,
        caller: &CallerGrant,
        scope: &Scope,
        operation: impl FnOnce(&mut Records) -> Result<T>,
    ) -> Result<T> {
        if scope.owner != caller.owner() || scope.expires <= self.now() {
            return Err(Failure::NotFound);
        }
        self.with_binding(caller, &scope.binding, operation)
    }
    pub(super) fn scope_target(&self, caller: &CallerGrant, id: Id) -> Result<Arc<Scope>> {
        self.check(caller)?;
        let scope = self
            .records
            .lock()
            .map_err(|_| Failure::Internal)?
            .scopes
            .get(&id.as_uuid())
            .cloned()
            .ok_or(Failure::NotFound)?;
        self.with_target(caller, &scope, |_| Ok(()))?;
        Ok(scope)
    }
}
