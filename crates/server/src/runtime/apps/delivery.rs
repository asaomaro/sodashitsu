//! pump owns Registry. This adapter adds Source/Model/Journal checks without
//! re-entering Registry and records enqueue before the author can complete.
use super::{
    journal::{Completion, Effect, Status as Progress},
    *,
};
use sodashitsu_apps::{AuthorResult, CallTarget, JsonText};
use sodashitsu_extension_host::controller::ports::ActionDelivery;
impl Broker {
    pub(in crate::runtime) fn send_app_call(
        &self,
        context: &RunContext,
        id: Id,
        target: &CallTarget,
        send: &mut dyn FnMut() -> ActionDelivery,
    ) -> ActionDelivery {
        let result = (|| -> Result<ActionDelivery> {
            let (document, revision) = self.source.current_with_revision()?;
            let binding = targets::fixed(&document, target)?;
            binding.permitted(context)?;
            self.source.with_version(&document, revision, || {
                let state = self.state.lock().map_err(|_| Error::Internal)?;
                let current = state
                    .operations
                    .get(&target.run_id())
                    .ok_or(Error::Conflict)?;
                if target.run_id().to_string() != context.authority.run_id().as_str()
                    || target.extension_key().as_str() != context.app_declarations().key()
                    || current.version != target.registration_version()
                {
                    return Err(Error::Conflict);
                }
                self.journal.with_call(id, |r, request| {
                    r.caller.check()?;
                    if r.target.as_ref() != Some(target)
                        || r.status != Progress::Queued
                        || r.effect != Effect::None
                        || !current
                            .definitions
                            .operations()
                            .iter()
                            .any(|d| d.name() == request.operation())
                    {
                        return Err(Error::Conflict);
                    }
                    let delivered = send();
                    if delivered == ActionDelivery::Accepted {
                        r.status = Progress::Running;
                        r.effect = Effect::Enqueued;
                    }
                    Ok(delivered)
                })
            })?
        })();
        result.unwrap_or(ActionDelivery::Stale)
    }
    pub(in crate::runtime) fn app_not_sent(
        &self,
        context: &RunContext,
        id: Id,
        target: &CallTarget,
    ) {
        let _ = self.journal.with_call(id, |r, _| {
            if r.target.as_ref() == Some(target)
                && target.run_id().to_string() == context.authority.run_id().as_str()
                && target.extension_key().as_str() == context.app_declarations().key()
                && r.effect == Effect::None
            {
                r.finish(
                    Completion::rejected("not_sent"),
                    tokio::time::Instant::now(),
                );
            }
            Ok(())
        });
    }
    pub(super) fn author_result(
        &self,
        context: &RunContext,
        result: AuthorResult,
    ) -> Result<serde_json::Value> {
        let (document, revision) = self.source.current_with_revision()?;
        let run = Id::parse(context.authority.run_id().as_str()).map_err(|_| Error::Internal)?;
        // Read the immutable pending target only; recheck it under all guards.
        let target = self.journal.with_call(result.call_id(), |r, _| {
            r.target.clone().ok_or(Error::Conflict)
        })?;
        let binding = targets::fixed(&document, &target)?;
        let scope = binding.scope();
        let pane = binding.pane.id.to_string();
        context
            .authority
            .with_pane_binding(&pane, &scope, None, || {
                self.source.with_version(&document, revision, || {
                    let state = self.state.lock().map_err(|_| Error::Internal)?;
                    if !state.contexts.contains_key(&run)
                        || target.run_id() != run
                        || binding.key() != context.app_declarations().key()
                    {
                        return Err(Error::Conflict);
                    }
                    binding.permitted(context)?;
                    self.journal.with_call(result.call_id(), |r, _| {
                        if r.target.as_ref() != Some(&target)
                            || r.effect != Effect::Enqueued
                            || r.status != Progress::Running
                        {
                            return Err(Error::Conflict);
                        }
                        // Current register may have changed; this sent call retains its
                        // fixed old registration version until this single completion.
                        let completed = Completion {
                            status: if result.ok() {
                                Progress::Succeeded
                            } else {
                                Progress::Rejected
                            },
                            effect: Effect::Enqueued,
                            error: if result.ok() {
                                None
                            } else {
                                Some("author_error")
                            },
                            result_json: result
                                .result()
                                .map(JsonText::result)
                                .transpose()
                                .map_err(|_| Error::Internal)?,
                            author_error: result.error().map(str::to_owned),
                            cleanup_incomplete: false,
                        };
                        r.finish(completed, tokio::time::Instant::now());
                        Ok(serde_json::json!({"accepted":true}))
                    })
                })
            })
            .map_err(|_| Error::Conflict)??
    }
}
