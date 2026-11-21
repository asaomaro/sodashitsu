//! The pane Hub attests to a live notification before its decision is stored.
use super::{BindingScope, ConnectionGrant, Hub, Job};
use crate::{
    auth::Secret,
    runtime::{Error, agents},
};
use sodashitsu_agent_observation::Request;
use sodashitsu_protocol::notifications::{Kind, Notice, Target};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use tokio::sync::oneshot;
use uuid::Uuid;

#[derive(Clone)]
pub(super) struct WaitingNotice {
    notice: Notice,
    retired: Arc<AtomicBool>,
}

impl WaitingNotice {
    pub(super) fn new() -> Option<Self> {
        Some(Self {
            notice: Notice {
                notice_id: sodashitsu_domain::new_id().ok()?,
                kind: Kind::Waiting,
            },
            retired: Arc::new(AtomicBool::new(false)),
        })
    }

    pub(super) fn current(&self) -> Option<Notice> {
        (!self.retired.load(Ordering::Acquire)).then_some(self.notice)
    }

    pub(super) fn retire(&self) {
        self.retired.store(true, Ordering::Release);
    }
}

pub(in crate::runtime) struct NotificationRequest {
    pub target: Target,
    pub connection: ConnectionGrant,
    pub session: Secret,
    pub expected: Option<Uuid>,
    pub deadline: Instant,
}

pub(super) struct Lookup {
    pub(super) target: Target,
    pub(super) scope: BindingScope,
    pub(super) connection: ConnectionGrant,
    pub(super) expected: Option<Uuid>,
    pub(super) deadline: Instant,
    pub(super) reply: oneshot::Sender<agents::Result<Option<Notice>>>,
}

impl Hub {
    pub(in crate::runtime) async fn notification(
        &self,
        request: NotificationRequest,
    ) -> agents::Result<Option<Notice>> {
        let NotificationRequest {
            target,
            connection,
            session,
            expected,
            deadline,
        } = request;
        if !connection.is_normal_for(&self.clients) {
            return Err(agents::Failure::Unauthorized);
        }
        if Instant::now() >= deadline {
            return Err(agents::Failure::Cancelled);
        }
        connection
            .check_session(&session)
            .map_err(agents::runtime)?;
        let location = Request::new(target.workspace_id, target.pane_id, target.run_id)
            .map_err(|_| agents::Failure::Invalid)?;
        let caller = self.agents.caller(session)?;
        let target_scope = self.agents.bind(caller, location)?;
        let scope = self.binding_scope(target_scope).await?;
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::Notification(Lookup {
                target,
                scope,
                connection,
                expected,
                deadline,
                reply,
            }))
            .map_err(super::queue_error)
            .map_err(agents::runtime)?;
        receive.await.map_err(|_| agents::runtime(Error::Closed))?
    }
}
