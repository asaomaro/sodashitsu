use super::*;
pub(super) enum QueueJob {
    Local(Job),
    Operator(operator::Job),
}
impl QueueJob {
    pub(super) async fn run(self, broker: Arc<Broker>) {
        match self {
            Self::Local(job) => job.run(broker).await,
            Self::Operator(job) => job.run(broker).await,
        }
    }
}
pub(super) struct Job {
    pub id: Uuid,
    target: targets::Target,
    input: Prepare,
    done: oneshot::Sender<()>,
}
impl Job {
    pub async fn run(self, broker: Arc<Broker>) {
        let admitted = broker.with_target(&self.target, |records| {
            let record = records.values.get(&self.id).ok_or(Error::NotFound)?;
            if record.cancelled
                || record.state != TaskState::Preparing
                || record.expires <= broker.now()
            {
                return Err(Error::Closed);
            }
            Ok(())
        });
        let result = match admitted {
            Err(_) => Err(ErrorCode::TaskStale),
            Ok(()) => broker
                .io
                .prepare(
                    self.target.binding.project.clone().into(),
                    self.input.task_file().clone(),
                    self.input.kind(),
                    broker.search_path.clone(),
                )
                .await
                .map_err(core_error),
        };
        match result {
            Ok(prepared) => {
                #[cfg(all(test, target_os = "linux"))]
                {
                    let gate = broker.prepared_gate.lock().unwrap().clone();
                    if let Some(gate) = gate {
                        let mut release = gate.release.subscribe();
                        gate.entered
                            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                        let _ = release.wait_for(|released| *released).await;
                    }
                }
                let mut prepared = Some(prepared);
                let ready = broker.with_target(&self.target, |records| {
                    let record = records.values.get_mut(&self.id).ok_or(Error::NotFound)?;
                    if record.cancelled
                        || record.state != TaskState::Preparing
                        || record.expires <= broker.now()
                    {
                        return Err(Error::Closed);
                    }
                    if record.prepared.is_some() {
                        return Err(Error::Internal);
                    }
                    record.prepared = prepared.take();
                    record.state = TaskState::Ready;
                    Ok(())
                });
                // Both success and stale/late result destruction occur outside Registry/Source/records.
                drop(prepared);
                if ready.is_err() {
                    broker.fail_preparing(self.id, ErrorCode::TaskStale);
                }
            }
            Err(code) => broker.fail_preparing(self.id, code),
        }
        let _ = self.done.send(());
    }
}
struct Reservation {
    status: TaskStatus,
    receive: Option<oneshot::Receiver<()>>,
}
impl Broker {
    fn fail_preparing(&self, id: Uuid, code: ErrorCode) {
        if let Ok(mut records) = self.records.lock() {
            if let Some(record) = records.values.get_mut(&id)
                && record.state == TaskState::Preparing
            {
                record.state = if code == ErrorCode::TaskCancelled {
                    TaskState::Cancelled
                } else {
                    TaskState::Failed
                };
                record.error = Some(code);
            }
        } else {
            self.clients.fault();
        }
    }
    pub(super) async fn prepare(
        self: &Arc<Self>,
        context: &RunContext,
        input: Prepare,
    ) -> Result<TaskStatus> {
        let target = self.select(context, &input.target())?;
        let id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
        let reservation = self.with_target(&target, |records| {
            let now = self.now();
            for record in records.values.values() {
                if record.target.same(&target)
                    && record.path == *input.task_file()
                    && !record.state.terminal()
                    && record.expires > now
                {
                    if record.kind != input.kind() {
                        return Err(Error::Conflict);
                    }
                    return Ok(Reservation {
                        status: record.status()?,
                        receive: None,
                    });
                }
            }
            if !records.can_retain(target.run()) {
                return Err(Error::Busy);
            }
            if records.values.contains_key(&id) {
                return Err(Error::Internal);
            }
            let permit = self.send.try_reserve().map_err(|_| Error::Busy)?;
            let record = Record {
                id,
                target: target.clone(),
                kind: input.kind(),
                path: input.task_file().clone(),
                state: TaskState::Preparing,
                pane: None,
                run: None,
                error: None,
                effect: SaveEffect::None,
                cleanup_incomplete: false,
                expires: now
                    .checked_add(limits::RECORD_TTL_MS)
                    .ok_or(Error::Internal)?,
                cancelled: false,
                prepared: None,
                start_deadline: None,
                cancel_reason: None,
                delivery_lost: None,
            };
            let status = record.status()?;
            let (done, receive) = oneshot::channel();
            records.values.insert(id, record);
            permit.send(QueueJob::Local(Job {
                id,
                target: target.clone(),
                input,
                done,
            }));
            Ok(Reservation {
                status,
                receive: Some(receive),
            })
        })?;
        if let Some(receive) = reservation.receive {
            let _ =
                tokio::time::timeout(Duration::from_millis(limits::IO_TIMEOUT_MS), receive).await;
            self.status(context, id)
        } else {
            Ok(reservation.status)
        }
    }
}
