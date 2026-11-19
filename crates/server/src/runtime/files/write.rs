use super::*;
use sodashitsu_persist::{TargetEffect, operation::Settlement};

impl Job {
    pub(super) fn write_id(&self) -> Option<Id> {
        match &self.input {
            Input::Save { document, .. } => Some(*document),
            _ => None,
        }
    }
}
fn code(error: Failure) -> core::ErrorCode {
    use super::core::ErrorCode as C;
    match error {
        Failure::Unauthorized | Failure::Cancelled => C::FileCancelled,
        Failure::NotFound => C::FileNotFound,
        Failure::Invalid => C::FileInvalid,
        Failure::Stale => C::FileStale,
        Failure::Busy => C::FileBusy,
        Failure::Timeout => C::FileTimeout,
        Failure::Changed => C::FileChanged,
        Failure::Unsupported => C::FileUnsupported,
        Failure::Io => C::FileIo,
        Failure::Internal => C::FileInternal,
    }
}

pub(in crate::runtime) fn settled_write_status(
    id: Id,
    path: core::FilePath,
    result: Result<core::Version>,
    settlement: Settlement,
) -> Result<WriteStatus> {
    let effect = match settlement.effect {
        TargetEffect::None => core::Effect::None,
        TargetEffect::Replaced => core::Effect::Replaced,
        TargetEffect::Unknown => core::Effect::Unknown,
    };
    let cleanup = settlement.cleanup_incomplete;
    let (state, error, version) = match result {
        Ok(version) if effect == core::Effect::Replaced && !cleanup => {
            (core::State::Saved, None, Some(version))
        }
        Err(error) if effect != core::Effect::Unknown && error != Failure::Internal => {
            let error = code(error);
            let state = if error == core::ErrorCode::FileCancelled && effect == core::Effect::None {
                core::State::Cancelled
            } else {
                core::State::Failed
            };
            (state, Some(error), None)
        }
        _ => (
            core::State::Unknown,
            Some(core::ErrorCode::FileResultUnknown),
            None,
        ),
    };
    WriteStatus::new(id, path, state, effect, cleanup, error, version).map_err(core_error)
}

impl Broker {
    /// Existing receipts never initiate a second write, even with different text.
    pub fn save(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: core::SaveRequest,
    ) -> Result<WriteStatus> {
        let deadline = Instant::now()
            .checked_add(Duration::from_millis(limits::WRITE_TIMEOUT_MS))
            .ok_or(Failure::Internal)?;
        self.save_before(caller, request, deadline)
    }
    pub(super) fn save_before(
        self: &Arc<Self>,
        caller: CallerGrant,
        request: core::SaveRequest,
        deadline: Instant,
    ) -> Result<WriteStatus> {
        self.check(&caller)?;
        self.prune()?;
        let id = *request.document_id();
        let (scope, ticket) = {
            let records = self.records.lock().map_err(|_| Failure::Internal)?;
            let doc = records
                .documents
                .get(&id.as_uuid())
                .filter(|d| d.scope.owner == caller.owner())
                .ok_or(Failure::NotFound)?;
            if doc.state != core::State::Idle {
                return doc.status();
            }
            if !doc.ticket.writable() {
                return Err(Failure::Unsupported);
            }
            (doc.scope.clone(), doc.ticket.clone())
        };
        let queue = self
            .queue
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let permit = self
            .send
            .clone()
            .try_reserve_owned()
            .map_err(|_| Failure::Busy)?;
        let (reply, _receive) = oneshot::channel();
        let mut job = Some(Job {
            id,
            caller: caller.clone(),
            bound: Bound::Scope(scope.clone()),
            input: Input::Save {
                document: id,
                ticket,
                text: request.text().clone(),
            },
            deadline,
            expires: scope.expires,
            expires_utc: scope.expires_utc,
            reply,
            queue: Some(queue),
        });
        let result = self.with_target(&caller, &scope, |records| {
            let doc = records
                .documents
                .get_mut(&id.as_uuid())
                .filter(|d| d.scope.owner == caller.owner())
                .ok_or(Failure::NotFound)?;
            if doc.state != core::State::Idle {
                return doc.status();
            }
            if doc.expires <= self.now() {
                return Err(Failure::NotFound);
            }
            doc.state = core::State::Queued;
            permit.send(job.take().ok_or(Failure::Internal)?);
            doc.status()
        });
        drop(job); // Potential large text and namespace references outside guards.
        result
    }
    pub(super) fn writing(&self, job: &Job) -> Result<()> {
        let Some(id) = job.write_id() else {
            return Ok(());
        };
        let Bound::Scope(scope) = &job.bound else {
            return Err(Failure::Internal);
        };
        self.with_target(&job.caller, scope, |records| {
            let doc = records
                .documents
                .get_mut(&id.as_uuid())
                .ok_or(Failure::NotFound)?;
            if doc.state != core::State::Queued {
                return Err(Failure::Internal);
            }
            doc.state = core::State::Writing;
            Ok(())
        })
    }
    pub(super) fn commit_current(
        &self,
        context: &sodashitsu_persist::operation::Context,
        caller: &CallerGrant,
        id: Id,
        scope: &Scope,
        deadline: Instant,
    ) -> core::Result<()> {
        #[cfg(all(test, target_os = "linux"))]
        let before = self.before_current.lock().unwrap().take();
        #[cfg(all(test, target_os = "linux"))]
        if let Some(gate) = before {
            gate.enter(context);
        }
        context.ensure_live().map_err(|_| core::Error::Cancelled)?;
        self.with_target(caller, scope, |records| {
            if Instant::now() >= deadline {
                return Err(Failure::Timeout);
            }
            let doc = records
                .documents
                .get_mut(&id.as_uuid())
                .ok_or(Failure::NotFound)?;
            if doc.state != core::State::Writing {
                return Err(Failure::Stale);
            }
            doc.state = core::State::Committed;
            Ok(())
        })
        .map_err(|e| match e {
            Failure::Busy => core::Error::Busy,
            Failure::Timeout => core::Error::TimedOut,
            Failure::Unauthorized | Failure::Cancelled => core::Error::Cancelled,
            Failure::Stale | Failure::NotFound => core::Error::Stale,
            _ => core::Error::Internal,
        })?;
        #[cfg(all(test, target_os = "linux"))]
        let after = self.after_current.lock().unwrap().take();
        #[cfg(all(test, target_os = "linux"))]
        if let Some(gate) = after {
            gate.enter(context);
        }
        Ok(())
    }
    /// Settlement does not reauthorize a past effect or depend on a live PJ.
    pub(super) fn settle_write(
        &self,
        id: Id,
        result: Result<core::Version>,
        settlement: Settlement,
    ) -> Result<()> {
        let mut records = self.records.lock().map_err(|_| Failure::Internal)?;
        let doc = records
            .documents
            .get_mut(&id.as_uuid())
            .ok_or(Failure::Internal)?;
        if doc.state.terminal() {
            return Ok(());
        }
        let status = settled_write_status(id, doc.ticket.path().clone(), result, settlement)?;
        doc.state = *status.state();
        doc.effect = *status.effect();
        doc.cleanup = *status.cleanup_incomplete();
        doc.error = *status.error();
        doc.version = status.version().clone();
        Ok(())
    }
    pub(super) fn reject_job(&self, job: &Job, failure: Failure) -> Result<()> {
        if let Some(id) = job.write_id() {
            self.settle_write(
                id,
                Err(failure),
                Settlement {
                    effect: TargetEffect::None,
                    cleanup_incomplete: false,
                    cleanup_os_code: None,
                    cancel_cause: None,
                },
            )?;
        }
        Ok(())
    }
}

impl Broker {
    pub(super) fn attach_monitor(
        &self,
        id: Id,
        monitor: sodashitsu_persist::operation::Cancellation,
    ) -> Result<()> {
        let mut records = self.records.lock().map_err(|_| Failure::Internal)?;
        let doc = records
            .documents
            .get_mut(&id.as_uuid())
            .ok_or(Failure::Internal)?;
        doc.monitor = Some(monitor);
        Ok(())
    }
    pub(super) async fn abandon(&self) -> Result<()> {
        let unsettled: Vec<_> = {
            let records = self.records.lock().map_err(|_| Failure::Internal)?;
            records
                .documents
                .values()
                .filter(|d| d.state != core::State::Idle && !d.state.terminal())
                .map(|d| (d.id, d.state, d.monitor.clone()))
                .collect()
        };
        for (id, state, monitor) in unsettled {
            let settlement = if let Some(monitor) = monitor {
                monitor.settled().await
            } else {
                Settlement {
                    effect: if state == core::State::Queued {
                        TargetEffect::None
                    } else {
                        TargetEffect::Unknown
                    },
                    cleanup_incomplete: false,
                    cleanup_os_code: None,
                    cancel_cause: None,
                }
            };
            self.settle_write(
                id,
                Err(if state == core::State::Queued {
                    Failure::Cancelled
                } else {
                    Failure::Internal
                }),
                settlement,
            )?;
        }
        Ok(())
    }
}
