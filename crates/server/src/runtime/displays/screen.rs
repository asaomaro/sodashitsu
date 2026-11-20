use super::{Broker, Error, Id, Result, State, Target, ViewAuthor, workspace};
use crate::runtime::lifecycle::ConnectionGrant;
use sodashitsu_display::{Now, Snapshot};
use sodashitsu_domain::SessionDocument;
use sodashitsu_extension_host::registration::Allow;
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
            &ViewAuthor,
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
                .author(snapshot.metadata().owner().id())
                .ok_or(Error::NotFound)?;
            (
                context,
                (snapshot.metadata().format() == sodashitsu_display::Format::ScriptHtml)
                    .then_some(Allow::ScriptHtml),
            )
        };
        let current = || {
            self.source.with_current(&expected, || {
                let mut state = self.state.lock().map_err(|_| Error::Internal)?;
                let now = self.now().map_err(|_| Error::Internal)?;
                let snapshot = state
                    .model
                    .observe(target, now)
                    .map_err(|_| Error::NotFound)?;
                let id = match &context {
                    ViewAuthor::Extension(context) => {
                        Id::parse(context.authority.run_id().as_str())
                            .map_err(|_| Error::Internal)?
                    }
                    #[cfg(target_os = "linux")]
                    ViewAuthor::Pane(author)
                        if author.pane == target.pane()
                            && super::pane_author::has_terminal(&expected, author.pane) =>
                    {
                        author.id
                    }
                    #[cfg(target_os = "linux")]
                    ViewAuthor::Pane(_) => return Err(Error::NotFound),
                };
                if snapshot.metadata().owner().id() != id {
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
                #[cfg(target_os = "linux")]
                let current_grant = slot.grant.clone();
                let apply = || {
                    operation(
                        &mut state,
                        &context,
                        now,
                        snapshot,
                        Arc::downgrade(&expected),
                    )
                };
                match &context {
                    ViewAuthor::Extension(_) => apply(),
                    #[cfg(target_os = "linux")]
                    ViewAuthor::Pane(author) => current_grant
                        .publish(|| author.while_current(apply).ok_or(Error::NotFound)?)?,
                }
            })?
        };
        match &context {
            ViewAuthor::Extension(context) => context
                .authority
                .with_pane_binding(&target.pane().to_string(), &binding, allow, current)
                .map_err(|_| Error::Unauthorized)?,
            #[cfg(target_os = "linux")]
            ViewAuthor::Pane(_) => current(),
        }
    }
}
