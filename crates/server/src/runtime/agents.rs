//! Actual readonly caller/Source/IO resources. HTTP/Hub wiring is a separate layer.
mod binding;
#[cfg(target_os = "linux")]
mod names;
#[cfg(target_os = "linux")]
pub(in crate::runtime) use names::{Named, Names, StartGrant, StartReservation, StartState};
mod resources;
use crate::runtime::Error;
#[cfg(target_os = "linux")]
pub(in crate::runtime) use binding::ForkReader;
pub(in crate::runtime) use binding::{Context, Target};
pub(in crate::runtime) use resources::{Admission, Read, Resources, Ticket};
use std::time::Duration;
pub(super) const IO_TIMEOUT: Duration = Duration::from_secs(1);
pub(super) const MAX_ACTIVE: usize = 2;
pub(super) const STARTS_PER_SECOND: u32 = 8;
pub(super) const RUN_INTERVAL: Duration = Duration::from_millis(250);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime) enum Failure {
    Unauthorized,
    NotFound,
    Invalid,
    Changed,
    Busy,
    Cancelled,
    Internal,
}
pub(in crate::runtime) type Result<T> = std::result::Result<T, Failure>;
pub(in crate::runtime) struct Job {
    pub admission: Admission,
    pub reply: ObservationReply,
}
pub(in crate::runtime) enum ObservationReply {
    Caller(tokio::sync::oneshot::Sender<Result<sodashitsu_agent_observation::Reply>>),
    #[cfg(target_os = "linux")]
    Display(
        tokio::sync::oneshot::Sender<Result<sodashitsu_agent_observation::Reply>>,
        std::sync::Weak<()>,
        super::lifecycle::ConnectionGrant,
    ),
    #[cfg(target_os = "linux")]
    Graph(tokio::sync::oneshot::Sender<Result<Option<GraphObservation>>>),
}

/// Only data committed at the actual PTY owner, with no screen or input data.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
pub(in crate::runtime) struct GraphObservation {
    pub state: sodashitsu_agent_observation::GraphState,
    pub kind: sodashitsu_agent_observation::Kind,
}
impl ObservationReply {
    pub(in crate::runtime) fn is_closed(&self) -> bool {
        match self {
            Self::Caller(reply) => reply.is_closed(),
            #[cfg(target_os = "linux")]
            Self::Display(reply, scope, _) => reply.is_closed() || scope.upgrade().is_none(),
            #[cfg(target_os = "linux")]
            Self::Graph(reply) => reply.is_closed(),
        }
    }

    pub(in crate::runtime) fn send(
        self,
        result: Result<sodashitsu_agent_observation::Reply>,
    ) -> bool {
        match self {
            Self::Caller(reply) => reply.send(result).is_ok(),
            #[cfg(target_os = "linux")]
            Self::Display(reply, scope, grant) => {
                scope.upgrade().is_some() && grant.check().is_ok() && reply.send(result).is_ok()
            }
            #[cfg(target_os = "linux")]
            Self::Graph(reply) => reply.send(result.map(|_| None)).is_ok(),
        }
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn send_graph(
        self,
        result: Result<sodashitsu_agent_observation::Reply>,
        observation: Option<GraphObservation>,
    ) -> bool {
        match self {
            Self::Graph(reply) => reply.send(result.map(|_| observation)).is_ok(),
            Self::Caller(reply) => reply.send(result).is_ok(),
            Self::Display(reply, scope, grant) => {
                scope.upgrade().is_some() && grant.check().is_ok() && reply.send(result).is_ok()
            }
        }
    }
}
impl Job {
    pub(in crate::runtime) fn reject(self, error: Failure) {
        let _ = self.reply.send(Err(error));
    }
}
pub(in crate::runtime) fn reply(
    request: sodashitsu_agent_observation::Request,
    status: sodashitsu_agent_observation::Status,
) -> Result<sodashitsu_agent_observation::Reply> {
    sodashitsu_agent_observation::Reply::new(request, now()?, status, None)
        .map_err(|_| Failure::Internal)
}
pub(in crate::runtime) fn now() -> Result<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| Failure::Internal)?
        .as_millis()
        .try_into()
        .map_err(|_| Failure::Internal)
}
pub(in crate::runtime) fn runtime(error: Error) -> Failure {
    match error {
        Error::Unauthorized => Failure::Unauthorized,
        Error::NotFound => Failure::NotFound,
        Error::Conflict => Failure::Changed,
        Error::Busy => Failure::Busy,
        Error::Closed => Failure::Cancelled,
        _ => Failure::Internal,
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
#[cfg(all(test, target_os = "linux"))]
pub(in crate::runtime) use tests::AdoptionGate;
