use super::{
    Broker, ClosedReason, Error, Id, OwnedEvent, Result, Target, Timestamp,
    journal::{Completion, Domain, Effect},
    settings,
};
use crate::{auth::Secret, runtime::lifecycle::ConnectionGrant};
use serde_json::{Value, json};
impl Broker {
    pub(in crate::runtime) fn operation(
        &self,
        secret: &Secret,
        grant: &ConnectionGrant,
        id: Id,
        domain: Domain,
    ) -> Result<Value> {
        grant.check_session(secret)?;
        self.operations.get(secret, id, domain)
    }
    pub(in crate::runtime) fn screen_action(
        &self,
        secret: &Secret,
        grant: ConnectionGrant,
        id: Id,
        target: Target,
        action: sodashitsu_display::Action,
    ) -> Result<Value> {
        grant.check_session(secret)?;
        let intent = json!({"kind":"action","target":target,"action":action});
        let owner = self
            .operations
            .reserve(secret, id, Domain::Display, intent)?;
        let result=self.with_view_target(&grant,target,true,true,|state,author,now,_,_| {
            let context = match author {
                super::ViewAuthor::Extension(context) => context,
                #[cfg(target_os = "linux")]
                super::ViewAuthor::Pane(_) => return Err(Error::NotFound),
            };
            let prepared=state.model.prepare_action(target,id,action,now).map_err(|_|Error::NotFound)?;
            let at=Timestamp::from_epoch_millis(now.wall_ms()).map_err(|_|Error::Internal)?.to_iso();
            let mut value=json!({"type":"display.action","paneId":target.pane(),"displayId":target.id(),"version":target.version(),"name":prepared.metadata().name(),
                "operationId":id,"action":prepared.action().name(),"at":at});
            if let Some(data)=prepared.action().data() {value["data"]=json!(data);}
            let event=OwnedEvent::from_value(value).map_err(|_|Error::Internal)?;
            let link=self.link.get().ok_or(Error::Unavailable)?;
            Ok(link.owned_event_deferred(context.authority.run_id(),event))
        });
        let result = result.and_then(|post| {
            if post.notify() {
                Ok(())
            } else {
                Err(Error::Busy)
            }
        });
        match result {
            Ok(()) => owner.finish(Completion::success(
                Effect::Enqueued,
                json!({"enqueued":true}),
            )),
            Err(error) => {
                owner.reject(error);
                return Err(error);
            }
        }
        self.operations.get(secret, id, Domain::Display)
    }
    pub(in crate::runtime) fn screen_close(
        &self,
        secret: &Secret,
        grant: ConnectionGrant,
        id: Id,
        target: Target,
        reason: ClosedReason,
    ) -> Result<Value> {
        grant.check_session(secret)?;
        if !matches!(
            reason,
            ClosedReason::Dismissed
                | ClosedReason::Navigated
                | ClosedReason::Unresponsive
                | ClosedReason::FocusSteal
                | ClosedReason::RenderFailed
        ) {
            return Err(Error::InvalidInput);
        }
        let owner = self.operations.reserve(
            secret,
            id,
            Domain::Display,
            json!({"kind":"close","target":target,"reason":reason}),
        )?;
        let result = self.with_view_target(&grant, target, false, false, |state, _, now, _, _| {
            let closed = state
                .model
                .dismiss(target, reason, now)
                .map_err(|_| Error::NotFound)?;
            Ok(state.removed(vec![closed]))
        });
        match result {
            Ok(events) => {
                self.announce(events, true);
                owner.finish(Completion::success(Effect::Applied, json!({"closed":true})));
            }
            Err(error) => {
                owner.reject(error);
                return Err(error);
            }
        }
        self.operations.get(secret, id, Domain::Display)
    }
    pub(in crate::runtime) fn settings_change(
        &self,
        secret: &Secret,
        grant: ConnectionGrant,
        id: Id,
        change: settings::Change,
    ) -> Result<Value> {
        grant.check_session(secret)?;
        let owner=self.operations.reserve(secret,id,Domain::Settings,json!({"kind":"settings","version":change.version,"script_html_enabled":change.script_html_enabled}))?;
        match self.change_preferences(grant, change) {
            Ok(ticket) => owner.settings(ticket),
            Err(error) => {
                owner.reject(error);
                return Err(error);
            }
        }
        self.operations.get(secret, id, Domain::Settings)
    }
}
