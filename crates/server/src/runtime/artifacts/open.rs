use super::*;
pub(super) struct Job {
    id: Uuid,
    input: Open,
    reply: oneshot::Sender<Result<Value>>,
    target: Target,
}
impl Job {
    pub async fn run(self, broker: Arc<Broker>) {
        let valid = broker.with_target(&self.target, |state| {
            let pending = state.pending.get(&self.id).ok_or(Error::Closed)?;
            if pending.cancelled || pending.deadline <= broker.now() {
                return Err(Error::Closed);
            }
            Ok(())
        });
        let result = if self.reply.is_closed() {
            Err(Error::Closed)
        } else if let Err(error) = valid {
            Err(error)
        } else {
            match broker
                .io
                .open(
                    self.target.binding.project.clone().into(),
                    self.input.path().clone(),
                    self.input.stamp(),
                )
                .await
            {
                Err(error) => Err(core(error)),
                Ok(file) => {
                    #[cfg(all(test, target_os = "linux"))]
                    {
                        let gate = broker.gate.lock().unwrap().clone();
                        if let Some(gate) = gate {
                            let released = gate.release.notified();
                            tokio::pin!(released);
                            released.as_mut().enable();
                            gate.arrivals
                                .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                            gate.entered.notify_one();
                            released.await;
                        }
                    }
                    if self.reply.is_closed() {
                        Err(Error::Closed)
                    } else {
                        broker.finish(
                            self.id,
                            &self.target,
                            file,
                            self.input.kind(),
                            self.input.stamp(),
                        )
                    }
                }
            }
        };
        if let Ok(mut state) = broker.state.lock() {
            state.pending.remove(&self.id);
        } else {
            broker.clients.fault();
        }
        let token = result
            .as_ref()
            .ok()
            .and_then(|v| v["token"].as_str())
            .and_then(|v| Token::parse(v).ok());
        if self.reply.send(result).is_err()
            && let Some(token) = token
        {
            let retired = broker
                .state
                .lock()
                .ok()
                .and_then(|mut state| state.retire(&token));
            drop(retired);
        }
    }
}
impl Broker {
    pub(super) async fn open(self: &Arc<Self>, context: &RunContext, input: Open) -> Result<Value> {
        let target = self.target(context, &input)?;
        let id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
        let (reply, receive) = oneshot::channel();
        self.with_target(&target, |state| {
            let now = self.now();
            if state.pending.len() >= limits::OPEN_ACTIVE
                || state.pending.len() + state.entries.len() >= limits::ENTRIES
            {
                return Err(Error::Busy);
            }
            let owner_count = state
                .entries
                .values()
                .filter(|e| e.target.run() == target.run())
                .count()
                + state
                    .pending
                    .values()
                    .filter(|p| p.target.run() == target.run())
                    .count();
            if owner_count >= limits::RUN_ENTRIES {
                return Err(Error::Busy);
            }
            if state.rates.len() >= limits::ENTRIES && !state.rates.contains_key(target.run()) {
                return Err(Error::Busy);
            }
            let rate = state.rates.entry(target.run().to_owned()).or_insert(Rate {
                since: now,
                count: 0,
            });
            if now.saturating_sub(rate.since) >= 1000 {
                rate.since = now;
                rate.count = 0;
            }
            if rate.count >= limits::RUN_OPENS_PER_SECOND {
                return Err(Error::Busy);
            }
            let permit = self.send.try_reserve().map_err(|_| Error::Busy)?;
            let deadline = now
                .checked_add(limits::IO_TIMEOUT_MS)
                .ok_or(Error::Internal)?;
            rate.count += 1;
            state.pending.insert(
                id,
                Reservation {
                    target: target.clone(),
                    cancelled: false,
                    deadline,
                },
            );
            permit.send(Job {
                id,
                input,
                reply,
                target: target.clone(),
            });
            Ok(())
        })?;
        receive.await.map_err(|_| Error::OutcomeUnknown)?
    }
    fn finish(
        &self,
        id: Uuid,
        target: &Target,
        file: Arc<SelectedFile>,
        kind: sodashitsu_artifacts::Kind,
        stamp: sodashitsu_artifacts::Stamp,
    ) -> Result<Value> {
        for _ in 0..4 {
            // Entropy is obtained outside the Registry/Source/Model guards.
            let token = Token::new().map_err(core)?;
            let result=self.with_target(target, |state| {
            let pending = state.pending.get(&id).ok_or(Error::Closed)?;
            let now = self.now();
            if pending.cancelled || pending.deadline <= now {
                return Err(Error::Closed);
            }
            if state.entries.contains_key(&token) {
                return Ok(None);
            }
            let expires = now.checked_add(limits::TTL_MS).ok_or(Error::Internal)?;
            let result =
                json!({"token":token.expose(),"path":token.path(),"expires_in_ms":limits::TTL_MS});
            state.pending.remove(&id);
            state.entries.insert(
                token,
                Entry {
                    id,
                    target: target.clone(),
                    file: file.clone(),
                    expires,
                    kind,
                    stamp,
                },
            );
            Ok(Some(result))
        })?;
            if let Some(result) = result {
                return Ok(result);
            }
        }
        Err(Error::Internal)
    }
}
