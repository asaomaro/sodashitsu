use super::*;

impl State {
    /// One retained stop waiter per live pane. A stalled observation never occupies the Hub.
    pub(super) fn stop_job(&mut self, job: super::super::AuthenticatedJob) {
        let super::super::AuthenticatedJob {
            secret,
            operation,
            reply,
        } = job;
        let Operation::Stop(id, run, grant) = operation else {
            unreachable!()
        };
        let prepared = (|| {
            if self.clients.status() != Status::Running {
                return Err(Error::Closed);
            }
            if !self.auth.verify_session(Some(&secret)) {
                return Err(Error::Unauthorized);
            }
            grant.check()?;
            let slot = self.slots.get_mut(&id).ok_or(Error::NotFound)?;
            if slot.run_id != Some(run) {
                return Err(Error::Conflict);
            }
            let Some(handle) = &slot.handle else {
                let report = slot.exit.as_ref().ok_or(Error::Conflict)?;
                if !snapshot::complete(report) {
                    return Err(Error::ShutdownIncomplete);
                }
                return Ok(Err(json!({"stopped":true,"exit":ExitInfo::from(report)})));
            };
            if slot.stop_pending && !handle.finished() {
                return Err(Error::Busy);
            }
            handle.stop();
            let completion = handle.completion();
            slot.stop_pending = true;
            #[cfg(target_os = "linux")]
            slot.clear_report();
            Ok(Ok(completion))
        })();
        match prepared {
            Err(error) => {
                let _ = reply.send(Err(error));
            }
            Ok(Err(value)) => {
                let _ = reply.send(Ok(value));
            }
            Ok(Ok(mut completed)) => {
                #[cfg(target_os = "linux")]
                self.forget_graph_run(id);
                let clients = self.clients.clone();
                self.stops.spawn(async move {
                    let result = loop {
                        if let Some(result) = completed.borrow_and_update().clone() {
                            break result.and_then(|report| {
                                if !snapshot::complete(&report) {
                                    return Err(Error::ShutdownIncomplete);
                                }
                                Ok(json!({"stopped":true,"exit":ExitInfo::from(&report)}))
                            });
                        }
                        if completed.changed().await.is_err() {
                            break Err(Error::ShutdownIncomplete);
                        }
                    };
                    if result.is_err() {
                        clients.fault();
                    }
                    let _ = reply.send(result);
                });
            }
        }
    }
}
