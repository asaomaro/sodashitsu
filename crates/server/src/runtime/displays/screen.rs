use super::{Broker, Error, Id, Result, State, Target, workspace};
use crate::runtime::lifecycle::ConnectionGrant;
use sodashitsu_display::{Now, Snapshot};
use sodashitsu_domain::SessionDocument;
use sodashitsu_extension_host::{controller::ports::RunContext, registration::Allow};
use std::sync::{Arc, Weak};
impl Broker {
    pub(super) fn with_view_target<T>(
        &self,
        grant: &ConnectionGrant,
        target: Target,
        prepared: bool,
        action: bool,
        operation: impl FnOnce(
            &mut State,
            &RunContext,
            Now,
            Snapshot,
            Weak<SessionDocument>,
        ) -> Result<T>,
    ) -> Result<T> {
        grant.check()?;
        let expected = self.source.current()?;
        let binding = workspace(&expected, target.pane()).map_err(|_| Error::NotFound)?;
        let (context, allow) = {
            let state = self.state.lock().map_err(|_| Error::Internal)?;
            let snapshot = state
                .model
                .observe(target, self.now().map_err(|_| Error::Internal)?)
                .map_err(|_| Error::NotFound)?;
            let context = state
                .contexts
                .get(&snapshot.metadata().owner().id())
                .cloned()
                .ok_or(Error::NotFound)?;
            (
                context,
                (snapshot.metadata().format() == sodashitsu_display::Format::ScriptHtml)
                    .then_some(Allow::ScriptHtml),
            )
        };
        context
            .authority
            .with_pane_binding(&target.pane().to_string(), &binding, allow, || {
                self.source.with_current(&expected, || {
                    let mut state = self.state.lock().map_err(|_| Error::Internal)?;
                    let now = self.now().map_err(|_| Error::Internal)?;
                    let snapshot = state
                        .model
                        .observe(target, now)
                        .map_err(|_| Error::NotFound)?;
                    if snapshot.metadata().owner().id()
                        != Id::parse(context.authority.run_id().as_str())
                            .map_err(|_| Error::Internal)?
                    {
                        return Err(Error::NotFound);
                    }
                    let slot = state
                        .views
                        .slots
                        .get_mut(&grant.id())
                        .ok_or(Error::Unauthorized)?;
                    slot.grant.check()?;
                    let subscription = slot.subscription.as_ref().ok_or(Error::Unauthorized)?;
                    if !subscription.panes.contains(&target.pane())
                        || !subscription.capabilities.accepts(snapshot.metadata())
                        || (prepared && !subscription.current_ready(target))
                        || (action && !subscription.capabilities.actions)
                    {
                        return Err(Error::Unauthorized);
                    }
                    if action {
                        slot.actions.admit(now).map_err(|_| Error::Busy)?;
                    }
                    operation(
                        &mut state,
                        &context,
                        now,
                        snapshot,
                        Arc::downgrade(&expected),
                    )
                })
            })
            .map_err(|_| Error::Unauthorized)??
    }
}
