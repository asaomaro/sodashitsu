use super::{
    Broker, Error, Failure, FilePath, Id, PathBuf, ProjectCheck, Record, Records, Result,
    RunContext, Snapshot, business, current_project, file_failure, limits, workspace,
};
use serde_json::Value;
use sodashitsu_extension_host::controller::ports::BusinessError;
use sodashitsu_tasks::{
    RelativePath, Target,
    extension_operator::{
        MAX_PROMPT_RECEIPTS, PROMPT_METHOD, Prompt, PromptOutcome, PromptReceipt, PromptRef,
        PromptState,
    },
    machine_operator::PromptDelivery,
};
use std::sync::Arc;

struct PromptRecord {
    receipt: PromptReceipt,
    body: Option<Snapshot>,
}

#[derive(Default)]
pub(super) struct PromptHistory {
    active: Option<PromptRecord>,
    finished: Vec<PromptReceipt>,
}

impl PromptHistory {
    pub(super) fn take_delivery(&mut self) -> Option<PromptDelivery> {
        let active = self.active.as_mut()?;
        let instruction = active.body.take()?;
        active.receipt.state = PromptState::Delivering;
        Some(PromptDelivery {
            instruction_id: active.receipt.instruction_id,
            instruction,
        })
    }

    pub(super) fn check_delivery(&self, instruction_id: Id) -> Result<()> {
        let receipt = self
            .receipts()
            .find(|receipt| receipt.instruction_id == instruction_id)
            .ok_or(Error::NotFound)?;
        if receipt.state != PromptState::Delivering {
            return Err(Error::Conflict);
        }
        Ok(())
    }

    pub(super) fn finish(&mut self, instruction_id: Id, result: PromptOutcome) -> Result<()> {
        self.check_delivery(instruction_id)?;
        let mut active = self.active.take().ok_or(Error::Internal)?;
        active.receipt.state = PromptState::Completed(result);
        self.finished.push(active.receipt);
        Ok(())
    }

    pub(super) fn retire_on_disconnect(&mut self) {
        if let Some(mut active) = self.active.take()
            && active.receipt.state == PromptState::Delivering
        {
            active.receipt.state = PromptState::Completed(PromptOutcome::Unknown);
            self.finished.push(active.receipt);
        }
    }

    fn receipts(&self) -> impl Iterator<Item = &PromptReceipt> {
        self.active
            .iter()
            .map(|active| &active.receipt)
            .chain(&self.finished)
    }

    #[cfg(test)]
    pub(in crate::runtime::tasks) fn body(&self) -> Option<&str> {
        self.active.as_ref()?.body.as_ref().map(Snapshot::as_str)
    }
}

enum Operation {
    Queue(RelativePath),
    Status(Id),
}

impl Operation {
    fn allowed(&self, record: &Record) -> bool {
        record.has_current_launch()
            || matches!(self, Self::Status(_)) && !record.prompts.finished.is_empty()
    }

    fn existing<'a>(&self, record: &'a Record) -> Result<Option<&'a PromptReceipt>> {
        let history = &record.prompts;
        match self {
            Self::Queue(file) => {
                if let Some(receipt) = history
                    .receipts()
                    .find(|receipt| *file == receipt.task_file)
                {
                    return Ok(Some(receipt));
                }
                if history.active.is_some() {
                    return Err(Error::Conflict);
                }
                if history.finished.len() >= MAX_PROMPT_RECEIPTS {
                    return Err(Error::ResourceLimit);
                }
                Ok(None)
            }
            Self::Status(id) => history
                .receipts()
                .find(|receipt| *id == receipt.instruction_id)
                .map(Some)
                .ok_or(Error::NotFound),
        }
    }
}

impl Broker {
    pub(super) async fn handle_operator_prompt(
        self: &Arc<Self>,
        context: &RunContext,
        method: &str,
        params: Value,
    ) -> std::result::Result<Value, BusinessError> {
        let invalid = |_| business(Error::InvalidInput);
        let result = if method == PROMPT_METHOD {
            let input = Prompt::from_value(params).map_err(invalid)?;
            self.operator_prompt(
                context,
                input.target(),
                input.request_id(),
                Operation::Queue(input.task_file().clone()),
            )
            .await
        } else {
            let input = PromptRef::from_value(params).map_err(invalid)?;
            self.operator_prompt(
                context,
                &input.target,
                input.request_id,
                Operation::Status(input.instruction_id),
            )
            .await
        };
        result
            .map(|receipt| receipt.to_value())
            .map_err(|error| match error {
                Error::InvalidInput => {
                    BusinessError::new("task_file_invalid", "追加指示ファイルを読めません")
                }
                Error::Conflict => BusinessError::new(
                    "task_conflict",
                    "ほかの追加指示を処理中か、受付状態が変わりました",
                ),
                Error::ResourceLimit => {
                    BusinessError::new("task_busy", "この起動依頼の追加指示の上限に達しました")
                }
                Error::Unavailable => {
                    BusinessError::new("task_unavailable", "追加指示の作業先を確認できません")
                }
                _ => business(error),
            })
    }

    async fn operator_prompt(
        self: &Arc<Self>,
        context: &RunContext,
        input: &Target,
        request_id: Id,
        operation: Operation,
    ) -> Result<PromptReceipt> {
        let target = self.select(context, input)?;
        let (check, read) = self.with_target(&target, |records| {
            let record = records
                .operators
                .get_mut(&request_id)
                .ok_or(Error::NotFound)?;
            if !record.target.same(&target) || record.expires <= self.now() {
                return Err(Error::NotFound);
            }
            record.retire_actor();
            if !operation.allowed(record) {
                return Err(Error::NotFound);
            }
            let check = ProjectCheck {
                id: request_id,
                target: target.clone(),
                project: record.project.clone().ok_or(Error::NotFound)?,
            };
            let read = match &operation {
                Operation::Queue(file) if matches!(operation.existing(record), Ok(None)) => {
                    Some(file.clone())
                }
                _ => None,
            };
            Ok((check, read))
        })?;
        let Some(path) = read else {
            return self
                .in_current_operator_project(
                    check,
                    Error::NotFound,
                    super::IO_TIME,
                    super::ProjectVerification::InRecord(
                        |_: &sodashitsu_persist::operation::Context,
                         _: &sodashitsu_persist::file::ParentDir<'_>| Ok(()),
                    ),
                    move |broker, check, records, _| {
                        broker.finalize_operator_prompt(check, records, operation, Ok(None))
                    },
                )
                .await;
        };
        let body = self
            .operator_prompt_file(check.clone(), path)
            .await?
            .map(Some);
        self.with_target(&check.target, |records| {
            self.finalize_operator_prompt(&check, records, operation, body)
        })
    }

    fn finalize_operator_prompt(
        &self,
        check: &ProjectCheck,
        records: &mut Records,
        operation: Operation,
        body: Result<Option<Snapshot>>,
    ) -> Result<PromptReceipt> {
        let request_id = check.id;
        let record = records
            .operators
            .get_mut(&request_id)
            .ok_or(Error::NotFound)?;
        if !check.matches(record) || record.expires <= self.now() {
            return Err(Error::NotFound);
        }
        record.retire_actor();
        if !operation.allowed(record) {
            return Err(Error::NotFound);
        }
        if let Some(receipt) = operation.existing(record)? {
            return Ok(receipt.clone());
        }
        let Operation::Queue(task_file) = operation else {
            return Err(Error::Internal);
        };
        // A completed instruction may have freed the slot during the physical check.
        // A new attempt must capture the file before that slot can be used.
        let body = body?.ok_or(Error::Conflict)?;
        let instruction_id = Id::parse(
            &sodashitsu_domain::new_id()
                .map_err(|_| Error::Internal)?
                .to_string(),
        )
        .map_err(|_| Error::Internal)?;
        let receipt = PromptReceipt {
            request_id,
            task_file,
            instruction_id,
            state: PromptState::Queued,
        };
        record.prompts.active = Some(PromptRecord {
            receipt: receipt.clone(),
            body: Some(body),
        });
        Ok(receipt)
    }

    async fn operator_prompt_file(
        self: &Arc<Self>,
        check: ProjectCheck,
        path: RelativePath,
    ) -> Result<Result<Snapshot>> {
        let path = FilePath::parse(path.as_str());
        let root = PathBuf::from(&check.target.binding.project);
        let broker = self.clone();
        self.operator_io(move |context| {
            let candidate = std::slice::from_ref(&check);
            let attest = || {
                broker
                    .resolve_operator_project(candidate, current_project(context, &root))
                    .map(|result| {
                        result.and_then(|project| {
                            if project.as_ref() == Some(&check.project) {
                                Ok(())
                            } else {
                                Err(Error::NotFound)
                            }
                        })
                    })
            };
            if let Err(error) = attest()? {
                return Ok(Err(error));
            }
            #[cfg(test)]
            {
                let pause = broker.operator_prompt_read_pause.lock().unwrap().take();
                if let Some(pause) = pause {
                    pause.wait();
                }
            }
            let result = path.and_then(|path| {
                workspace::read_scoped_bounded(
                    context,
                    &root,
                    &check.project,
                    &path,
                    limits::FILE_BYTES,
                )
            });
            #[cfg(test)]
            broker.pause_operator_observation();
            if matches!(result, Err(workspace::Error::Stale)) {
                return Ok(broker
                    .retire_observed_projects(candidate, None)
                    .and(Err(Error::NotFound)));
            }
            // A verified project's file error can defer to a concurrently
            // committed receipt. A failed scope check cannot expose it.
            Ok(attest()?.map(|()| {
                let read = result.map_err(|error| match file_failure(error) {
                    Failure::InvalidFile | Failure::Changed => Error::InvalidInput,
                    Failure::Timeout | Failure::Unavailable => Error::Unavailable,
                })?;
                Snapshot::new(Box::from(read.text.as_str())).map_err(|_| Error::InvalidInput)
            }))
        })
        .await
        .map_err(|_| Error::Unavailable)?
    }
}
