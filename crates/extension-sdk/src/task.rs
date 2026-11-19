//! Current task requests. Every helper sends once; unknown outcomes require
//! explicit status of the known ID, never an automatic start or prepare replay.
use crate::{CallOptions, Client, Error, ErrorKind, Result};
use serde_json::Value;
pub use sodashitsu_protocol::agent_report::Engine as OperatorEngine;
use sodashitsu_tasks::extension_operator::{
    CANCEL_METHOD, PROMPT_METHOD, PROMPT_STATUS_METHOD, REQUEST_METHOD, STATUS_METHOD,
};
pub use sodashitsu_tasks::extension_operator::{
    Create as OperatorRequest, Failure as OperatorFailure, Prompt as OperatorPrompt,
    PromptOutcome as OperatorPromptOutcome, PromptReceipt as OperatorPromptReceipt,
    PromptRef as OperatorPromptRef, PromptState as OperatorPromptState,
    RequestRef as OperatorRequestRef, State as OperatorState, Summary as OperatorSummary,
};
pub use sodashitsu_tasks::operator::LaunchFailure as OperatorLaunchFailure;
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

    /// Ask the operator to review an application-owned instruction. No agent starts here.
    pub async fn task_operator_request(
        &self,
        request: &OperatorRequest,
        options: CallOptions,
    ) -> Result<OperatorSummary> {
        let reply = self
            .task_call(REQUEST_METHOD, request.to_value(), options)
            .await?;
        let summary = OperatorSummary::from_value(reply).map_err(|_| protocol())?;
        if &summary.origin != request {
            return Err(protocol());
        }
        Ok(summary)
    }

    pub async fn task_operator_status(
        &self,
        request: &OperatorRequestRef,
        options: CallOptions,
    ) -> Result<OperatorSummary> {
        self.task_operator_known(STATUS_METHOD, request, options)
            .await
    }

    pub async fn task_operator_cancel(
        &self,
        request: &OperatorRequestRef,
        options: CallOptions,
    ) -> Result<OperatorSummary> {
        self.task_operator_known(CANCEL_METHOD, request, options)
            .await
    }

    /// Queue one additional instruction for the same app's launched operator request.
    pub async fn task_operator_prompt(
        &self,
        request: &OperatorPrompt,
        options: CallOptions,
    ) -> Result<OperatorPromptReceipt> {
        let reply = self
            .task_call(PROMPT_METHOD, request.to_value(), options)
            .await?;
        let receipt = OperatorPromptReceipt::from_value(reply).map_err(|_| protocol())?;
        if receipt.request_id != request.request_id() || &receipt.task_file != request.task_file() {
            return Err(protocol());
        }
        Ok(receipt)
    }

    /// Read the additional instruction receipt without sending or recreating the instruction.
    pub async fn task_operator_prompt_status(
        &self,
        request: &OperatorPromptRef,
        options: CallOptions,
    ) -> Result<OperatorPromptReceipt> {
        let reply = self
            .task_call(PROMPT_STATUS_METHOD, request.to_value(), options)
            .await?;
        let receipt = OperatorPromptReceipt::from_value(reply).map_err(|_| protocol())?;
        if receipt.request_id != request.request_id
            || receipt.instruction_id != request.instruction_id
        {
            return Err(protocol());
        }
        Ok(receipt)
    }

    async fn task_operator_known(
        &self,
        method: &str,
        request: &OperatorRequestRef,
        options: CallOptions,
    ) -> Result<OperatorSummary> {
        let params =
            serde_json::to_value(request).map_err(|_| Error::new(ErrorKind::InvalidInput))?;
        let reply = self.task_call(method, params, options).await?;
        let summary = OperatorSummary::from_value(reply).map_err(|_| protocol())?;
        if summary.request_id != request.request_id {
            return Err(protocol());
        }
        Ok(summary)
    }
}
