//! Current task requests. Every helper sends once; unknown outcomes require
//! explicit status of the known ID, never an automatic start or prepare replay.
use crate::{CallOptions, Client, Error, ErrorKind, Result};
use serde_json::Value;
pub use sodashitsu_tasks::{
    ErrorCode, Id, Kind, Kinds, Prepare, RelativePath, SaveEffect, State, Status, Target, TaskRef,
};

fn protocol() -> Error {
    Error::new(ErrorKind::Protocol)
}
impl Client {
    async fn task_call(&self, method: &str, params: Value, options: CallOptions) -> Result<Value> {
        if !self.hello().supports(method) {
            return Err(Error::new(ErrorKind::Unsupported));
        }
        self.call(method, Some(params), options)
            .await?
            .ok_or_else(protocol)
    }
    /// Availability means executable metadata only, not login/model readiness.
    pub async fn task_kinds(&self, target: &Target, options: CallOptions) -> Result<Kinds> {
        let params =
            serde_json::to_value(target).map_err(|_| Error::new(ErrorKind::InvalidInput))?;
        Kinds::from_value(self.task_call("task.kinds", params, options).await?)
            .map_err(|_| protocol())
    }
    /// Prepare snapshots instructions but creates no pane or agent process.
    pub async fn task_prepare(&self, request: &Prepare, options: CallOptions) -> Result<Status> {
        let params =
            serde_json::to_value(request).map_err(|_| Error::new(ErrorKind::InvalidInput))?;
        Prepare::from_value(params.clone()).map_err(|_| Error::new(ErrorKind::InvalidInput))?;
        let status = Status::from_value(self.task_call("task.prepare", params, options).await?)
            .map_err(|_| protocol())?;
        if status.kind() != request.kind() || status.task_file() != request.task_file() {
            return Err(protocol());
        }
        Ok(status)
    }
    async fn task_known(
        &self,
        method: &str,
        request: &TaskRef,
        options: CallOptions,
    ) -> Result<Status> {
        let params =
            serde_json::to_value(request).map_err(|_| Error::new(ErrorKind::InvalidInput))?;
        let status = Status::from_value(self.task_call(method, params, options).await?)
            .map_err(|_| protocol())?;
        if status.task_id() != request.task_id() {
            return Err(protocol());
        }
        Ok(status)
    }
    /// Start an existing prepared ID once. `started` acknowledges OS spawn only.
    pub async fn task_start(&self, request: &TaskRef, options: CallOptions) -> Result<Status> {
        self.task_known("task.start", request, options).await
    }
    /// Read a known task; never creates a replacement for an expired/missing ID.
    pub async fn task_status(&self, request: &TaskRef, options: CallOptions) -> Result<Status> {
        self.task_known("task.status", request, options).await
    }
    /// Cancel intent before commit. This never removes or kills an existing pane.
    pub async fn task_cancel(&self, request: &TaskRef, options: CallOptions) -> Result<Status> {
        self.task_known("task.cancel", request, options).await
    }
}
