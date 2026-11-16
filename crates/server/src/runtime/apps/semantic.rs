use super::{
    journal::{Domain, Intent, Reservation},
    operations::Registration,
    targets::Binding,
    *,
};
use serde_json::{Value, json};
use sodashitsu_apps::{AppCall, CallRequest, ExtensionKey, PublicOperation, Selector};
use sodashitsu_extension_host::controller::ports::OwnedEvent;
impl Broker {
    fn selected<T>(
        &self,
        caller: &CallerGrant,
        key: &ExtensionKey,
        selector: &Selector,
        action: impl FnOnce(&Binding<'_>, &RunContext, &Registration) -> Result<T>,
    ) -> Result<T> {
        caller.check()?;
        self.prune()?;
        let (document, revision) = self.source.current_with_revision()?;
        let binding = targets::resolve(&document, key, selector)?;
        let context = {
            let s = self.state.lock().map_err(|_| Error::Internal)?;
            s.contexts
                .values()
                .find(|c| c.app_declarations().key() == binding.key())
                .cloned()
                .ok_or(Error::NotFound)?
        };
        let scope = binding.scope();
        let pane = binding.pane.id.to_string();
        context
            .authority
            .with_pane_binding(&pane, &scope, None, || {
                self.source.with_version(&document, revision, || {
                    caller.check()?;
                    let s = self.state.lock().map_err(|_| Error::Internal)?;
                    let run = Id::parse(context.authority.run_id().as_str())
                        .map_err(|_| Error::Internal)?;
                    if !s
                        .contexts
                        .get(&run)
                        .is_some_and(|c| Arc::ptr_eq(c, &context))
                    {
                        return Err(Error::Conflict);
                    }
                    let registration = s.operations.get(&run).ok_or(Error::NotFound)?;
                    binding.permitted(&context)?;
                    action(&binding, &context, registration)
                })
            })
            .map_err(|_| Error::Conflict)??
    }
    pub(in crate::runtime) fn list_operations(
        &self,
        caller: &CallerGrant,
        key: &ExtensionKey,
        selector: &Selector,
    ) -> Result<Value> {
        self.selected(caller, key, selector, |binding, context, registration| {
            let operations = registration
                .definitions
                .operations()
                .iter()
                .map(PublicOperation::from_definition)
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|_| Error::Internal)?;
            let run =
                Id::parse(context.authority.run_id().as_str()).map_err(|_| Error::Internal)?;
            Ok(json!({"target":binding.target(run,registration.version)?,"operations":operations}))
        })
    }
    pub(in crate::runtime) fn semantic_call(
        &self,
        caller: CallerGrant,
        request: CallRequest,
    ) -> Result<Value> {
        let intent = Intent::Call(Arc::new(request.clone()));
        if let Some(value) = self.journal.known(&caller, &intent)? {
            return Ok(value);
        }
        let link = self.link.get().ok_or(Error::Unavailable)?;
        let id = request.call_id();
        let accepted = self.selected(
            &caller,
            request.extension_key(),
            request.target(),
            |binding, context, registration| {
                if !registration
                    .definitions
                    .operations()
                    .iter()
                    .any(|d| d.name() == request.operation())
                {
                    return Err(Error::NotFound);
                }
                let run =
                    Id::parse(context.authority.run_id().as_str()).map_err(|_| Error::Internal)?;
                let target = binding.target(run, registration.version)?;
                let call = AppCall::new(
                    id,
                    request.operation().clone(),
                    target.clone(),
                    request.params().clone(),
                )
                .map_err(|_| Error::InvalidInput)?;
                match self.journal.reserve(caller.clone(), intent, Some(target))? {
                    Reservation::Known(value) => Ok(Err(value)),
                    Reservation::New(actual) => {
                        debug_assert_eq!(actual, id);
                        Ok(Ok((context.clone(), call)))
                    }
                }
            },
        )?;
        let (context, call) = match accepted {
            Err(value) => return Ok(value),
            Ok(pair) => pair,
        };
        // Queue admission and notification happen after Registry/Doc/Model guards.
        let queued = OwnedEvent::from_app_call(call)
            .is_ok_and(|event| link.owned_event(context.authority.run_id(), event));
        if !queued {
            self.journal.invalidate(
                |r| {
                    r.target.as_ref().is_some_and(|t| {
                        t.run_id().to_string() == context.authority.run_id().as_str()
                    }) && r.caller.owner() == caller.owner()
                        && r.deadline > tokio::time::Instant::now()
                        && r.call_id() == Some(id)
                },
                "queue_rejected",
            )?;
        }
        self.journal.get(&caller, id, Domain::Call)
    }
    pub(in crate::runtime) fn call_operation(&self, caller: &CallerGrant, id: Id) -> Result<Value> {
        self.journal.get(caller, id, Domain::Call)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
