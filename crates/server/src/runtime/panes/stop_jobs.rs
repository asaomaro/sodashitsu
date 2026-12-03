use super::*;

impl State {
    /// One retained stop waiter per live pane. A stalled observation never occupies the Hub.
    pub(super) fn stop_job(&mut self, job: super::super::AuthenticatedJob) {
        let super::super::AuthenticatedJob {
            secret,
            operation,
            reply,
        } = job;
        #[cfg(target_os = "linux")]
        let mut desktop = None;
        let (id, run, grant) = match operation {
            Operation::Stop(id, run, grant) => (id, run, grant),
            #[cfg(target_os = "linux")]
            Operation::DesktopStop(target) => {
                let ids = (
                    target.binding.pane_id,
                    target.binding.run_id,
                    target.grant.clone(),
                );
                desktop = Some(target);
                ids
            }
            _ => unreachable!(),
        };
        let prepared = (|| {
            if self.clients.status() != Status::Running {
                return Err(Error::Closed);
            }
            if !self.auth.verify_session(Some(&secret)) {
                return Err(Error::Unauthorized);
            }
            grant.check()?;
            #[cfg(target_os = "linux")]
            if let Some(target) = &desktop {
                let document = self.current()?;
                if !super::desktop_conversation::binding_is_current(&document, &target.binding) {
                    return Err(Error::Conflict);
                }
            }
            let slot = self.slots.get_mut(&id).ok_or(Error::NotFound)?;
            if slot.run_id != Some(run) {
                return Err(Error::Conflict);
            }
            let Some(handle) = &slot.handle else {
                #[cfg(target_os = "linux")]
                if desktop.is_some() {
                    return Err(Error::Conflict);
                }
                let report = slot.exit.as_ref().ok_or(Error::Conflict)?;
                if !snapshot::complete(report) {
                    return Err(Error::ShutdownIncomplete);
                }
                return Ok(Err(json!({"stopped":true,"exit":ExitInfo::from(report)})));
            };
            if slot.stop_pending && !handle.finished() {
                return Err(Error::Busy);
            }
            #[cfg(target_os = "linux")]
            if let Some(target) = desktop {
                grant.publish(|| {
                    if std::time::Instant::now() >= target.deadline
                        || std::time::Instant::now() >= target.proof.expires
                        || target.verified_at.elapsed() >= sodashitsu_pty::INPUT_PROOF_FRESHNESS
                        || !target.run.is_current()
                        || !target.proof.current()
                    {
                        return Err(Error::Conflict);
                    }
                    handle.stop();
                    Ok(())
                })??;
            } else {
                handle.stop();
            }
            #[cfg(not(target_os = "linux"))]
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
