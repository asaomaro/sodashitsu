//! The pane Hub attests to a live notification before its decision is stored.
use super::{BindingScope, ConnectionGrant, Hub, Job};
use crate::{
    auth::Secret,
    runtime::{Error, agents, lifecycle::RunSendGate},
};
use sodashitsu_agent_observation::Request;
use sodashitsu_protocol::notifications::{Kind, Notice, Target};
use std::{
    sync::{Arc, Weak},
    time::Instant,
};
use tokio::sync::oneshot;
use uuid::Uuid;

#[derive(Clone)]
pub(super) struct WaitingNotice {
    notice: Notice,
    live: Arc<RunSendGate>,
}

impl WaitingNotice {
    pub(super) fn new() -> Option<Self> {
        Some(Self {
            notice: Notice {
                notice_id: sodashitsu_domain::new_id().ok()?,
                kind: Kind::Waiting,
            },
            live: Arc::default(),
        })
    }

    pub(super) fn current(&self) -> Option<Notice> {
        self.live.while_open(|| self.notice)
    }

    pub(super) fn retire(&self) {
        self.live.close();
    }
}

#[derive(Default)]
pub(super) struct NoticeState {
    waiting: Option<WaitingNotice>,
    empty: Option<Arc<RunSendGate>>,
}

impl NoticeState {
    pub(super) fn begin_waiting(&mut self) {
        if self
            .waiting
            .as_ref()
            .and_then(WaitingNotice::current)
            .is_some()
        {
            return;
        }
        if let Some(waiting) = WaitingNotice::new() {
            if let Some(empty) = self.empty.take() {
                empty.close();
            }
            self.waiting = Some(waiting);
        }
    }

    pub(super) fn retire_waiting(&mut self) {
        if let Some(waiting) = self.waiting.take() {
            waiting.retire();
        }
    }

    pub(super) fn waiting(&self) -> Option<WaitingNotice> {
        self.waiting.clone()
    }

    pub(super) fn observe(&mut self) -> (Option<Notice>, Weak<RunSendGate>) {
        if let Some(waiting) = &self.waiting
            && let Some(notice) = waiting.current()
        {
            return (Some(notice), Arc::downgrade(&waiting.live));
        }
        (
            None,
            Arc::downgrade(self.empty.get_or_insert_with(Arc::default)),
        )
    }
}

pub(in crate::runtime) struct ObservedNotice {
    pub notice: Option<Notice>,
    pub generation: Weak<RunSendGate>,
    pub scope: BindingScope,
    pub connection: ConnectionGrant,
    pub deadline: Instant,
}

pub(in crate::runtime) struct NotificationRequest {
    pub target: Target,
    pub connection: ConnectionGrant,
    pub session: Secret,
    pub expected: Option<Uuid>,
    pub deadline: Instant,
    pub admission: Arc<RunSendGate>,
}

pub(super) struct Lookup {
    pub(super) target: Target,
    pub(super) scope: BindingScope,
    pub(super) connection: ConnectionGrant,
    pub(super) expected: Option<Uuid>,
    pub(super) deadline: Instant,
    pub(super) admission: Arc<RunSendGate>,
    pub(super) reply: oneshot::Sender<agents::Result<ObservedNotice>>,
}

impl Hub {
    pub(in crate::runtime) async fn notification(
        &self,
        request: NotificationRequest,
    ) -> agents::Result<ObservedNotice> {
        let NotificationRequest {
            target,
            connection,
            session,
            expected,
            deadline,
            admission,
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
                admission,
                reply,
            }))
            .map_err(super::queue_error)
            .map_err(agents::runtime)?;
        receive.await.map_err(|_| agents::runtime(Error::Closed))?
    }
}
