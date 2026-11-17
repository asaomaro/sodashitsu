//! Internal readonly consumer bridge. No wire construction or synthetic caller.
use super::*;
#[derive(Clone, PartialEq, Eq)]
pub(in crate::runtime) struct InspectionBinding {
    binding: Binding,
    owner: Verifier,
}
impl InspectionBinding {
    pub(in crate::runtime) fn project(&self) -> &str {
        &self.binding.project
    }
    pub(in crate::runtime) fn workspace(&self) -> uuid::Uuid {
        self.binding.workspace
    }
    pub(in crate::runtime) fn epoch(&self) -> u64 {
        self.binding.epoch
    }
}
impl Broker {
    pub(in crate::runtime) fn inspection_binding(
        &self,
        caller: &CallerGrant,
        workspace: Id,
    ) -> Result<InspectionBinding> {
        Ok(InspectionBinding {
            binding: self.binding(caller, workspace.as_uuid())?,
            owner: caller.owner(),
        })
    }
    /// Only small validation/swap closures belong here. No IO/await/large Drop.
    /// Lock order remains Source -> files records -> consumer records.
    pub(in crate::runtime) fn with_inspection<T>(
        &self,
        caller: &CallerGrant,
        binding: &InspectionBinding,
        operation: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.check(caller)?;
        if binding.owner != caller.owner() {
            return Err(Failure::NotFound);
        }
        self.with_binding(caller, &binding.binding, |_| operation())
    }
}
