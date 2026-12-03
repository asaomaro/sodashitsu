//! Resolve persistent desktop bindings against the Hub's actual owned runs.
use super::{
    Job, Operation, State,
    owner::{PromptAuthority, PromptInput},
    snapshot,
};
use crate::runtime::{
    Error, Result, agents,
    lifecycle::ConnectionGrant,
    operator_requests::desktop::LaunchJob,
    panes::{BindingRun, Hub, PinnedActor, PromptActor, Source, queue_error},
};
use sodashitsu_agent_observation::Kind;
use sodashitsu_domain::{DesktopBinding, SessionDocument};
use sodashitsu_protocol::desktop_conversation::State as View;
use sodashitsu_pty::{InputGate, InputWrite};
use sodashitsu_tasks::operator::{Activation, LaunchFailure};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;
use uuid::Uuid;

pub(in crate::runtime) struct Selection {
    pub binding: Option<DesktopBinding>,
    pub state: View,
    pub run: Option<BindingRun>,
}

pub(in crate::runtime) struct ActionTarget {
    pub binding: DesktopBinding,
    pub run: BindingRun,
    pub proof: PinnedActor,
    pub verified_at: Instant,
    pub grant: ConnectionGrant,
    pub deadline: Instant,
}

pub(in crate::runtime::panes) struct DesktopPrompt {
    target: ActionTarget,
    actor: PromptActor,
    text: Arc<str>,
    manual_input: u64,
    reply: oneshot::Sender<Result<sodashitsu_pty::PendingInput>>,
}

pub(in crate::runtime::panes) struct Authority {
    target: ActionTarget,
    source: Source,
    manual_input: u64,
}

impl Authority {
    pub(in crate::runtime::panes) fn with_current<T>(
        &self,
        write: impl FnOnce() -> T,
    ) -> Option<T> {
        let t = &self.target;
        if Instant::now() >= t.deadline || Instant::now() >= t.proof.expires {
            return None;
        }
        self.source
            .with_current_document(|document| {
                if !binding_is_current(document, &t.binding) {
                    return None;
                }
                t.grant
                    .publish(|| {
                        t.run
                            .while_current(|| {
                                (t.run.manual_input_generation() == self.manual_input
                                    && t.proof.current())
                                .then(write)
                            })
                            .flatten()
                    })
                    .ok()
                    .flatten()
            })
            .ok()
            .flatten()
    }
}

pub(in crate::runtime) fn binding_is_current(
    document: &SessionDocument,
    binding: &DesktopBinding,
) -> bool {
    document.desktop_bindings().contains(binding)
        && document
            .snapshot()
            .workspaces
            .iter()
            .find(|workspace| workspace.id == binding.workspace_id)
            .and_then(|workspace| workspace.tabs.iter().find(|tab| tab.id == binding.tab_id))
            .is_some_and(|tab| {
                tab.panes
                    .iter()
                    .any(|pane| pane.id == binding.pane_id && pane.content.terminal().is_some())
            })
}

impl Hub {
    pub(in crate::runtime) async fn desktop_selection(&self, device: Uuid) -> Result<Selection> {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::DesktopSelection(device, reply))
            .map_err(queue_error)?;
        tokio::time::timeout(Duration::from_secs(2), receive)
            .await
            .map_err(|_| Error::Busy)?
            .map_err(|_| Error::Closed)?
    }

    pub(in crate::runtime) fn desktop_binding_current(
        &self,
        binding: &DesktopBinding,
    ) -> Result<bool> {
        self.source()
            .with_current_document(|document| binding_is_current(document, binding))
    }

    pub(in crate::runtime) async fn stop_desktop(
        &self,
        secret: crate::auth::Secret,
        target: ActionTarget,
    ) -> Result<()> {
        self.call(secret, Operation::DesktopStop(target))
            .await
            .map(|_| ())
    }

    pub(in crate::runtime) async fn send_desktop(
        &self,
        target: ActionTarget,
        id: Uuid,
        kind: Kind,
        context: Arc<agents::Context>,
        text: String,
        manual_input: u64,
    ) -> Result<InputWrite> {
        let (reply, receive) = oneshot::channel();
        let deadline = target.deadline;
        self.send
            .try_send(Job::DesktopPrompt(DesktopPrompt {
                target,
                actor: PromptActor { id, kind, context },
                text: text.into(),
                manual_input,
                reply,
            }))
            .map_err(queue_error)?;
        tokio::time::timeout_at((deadline + Duration::from_millis(250)).into(), async {
            let pending = receive.await.map_err(|_| Error::OutcomeUnknown)??;
            Ok(pending.wait().await)
        })
        .await
        .map_err(|_| Error::OutcomeUnknown)?
    }
}

impl State {
    pub(super) fn desktop_prompt(&mut self, job: DesktopPrompt) {
        let DesktopPrompt {
            target,
            actor,
            text,
            manual_input,
            reply,
        } = job;
        let deadline = target
            .deadline
            .min(Instant::now() + super::prompt_input::WRITE_TIME);
        let scope = Arc::new(Authority {
            target,
            source: self.source.clone(),
            manual_input,
        });
        if reply.is_closed() || Instant::now() >= deadline || scope.with_current(|| ()).is_none() {
            let _ = reply.send(Err(Error::Conflict));
            return;
        }
        let binding = &scope.target.binding;
        let Some(slot) = self
            .slots
            .get_mut(&binding.pane_id)
            .filter(|slot| slot.active_run(binding.run_id))
        else {
            let _ = reply.send(Err(Error::Conflict));
            return;
        };
        if slot
            .active_prompt
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .is_some_and(|gate| gate.is_current())
        {
            let _ = reply.send(Err(Error::Busy));
            return;
        }
        let Some(handle) = slot.handle.as_ref() else {
            let _ = reply.send(Err(Error::Conflict));
            return;
        };
        let current = Arc::new(InputGate::default());
        slot.active_prompt = Some(Arc::downgrade(&current));
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(b'\r');
        handle.input_tracked(PromptInput {
            scope: PromptAuthority::Desktop {
                proof: scope.target.proof.clone(),
                authority: scope,
                text,
            },
            current,
            notice: slot.notices.waiting(),
            observed: Some(actor),
            bytes,
            deadline,
            verify: Box::pin(std::future::ready(Ok(()))),
            reply,
        });
    }

    pub(super) async fn check_desktop_start(
        &mut self,
        document: &SessionDocument,
        job: &LaunchJob,
    ) -> std::result::Result<(), Activation> {
        let binding = document
            .desktop_bindings()
            .iter()
            .find(|binding| binding.device_id == job.device());
        if binding.map(|binding| binding.binding_revision) != job.expected_revision() {
            return Err(Activation::Failed(LaunchFailure::ProjectChanged));
        }
        if let Some(binding) = binding {
            let selection = self.select_desktop_binding(document, binding).await;
            if selection.state != View::Stopped {
                return Err(if selection.state == View::Unknown {
                    Activation::Unknown
                } else {
                    Activation::Failed(LaunchFailure::ProjectChanged)
                });
            }
        }
        Ok(())
    }

    pub(super) async fn desktop_selection(&mut self, device: Uuid) -> Result<Selection> {
        let document = self.current()?;
        let Some(binding) = document
            .desktop_bindings()
            .iter()
            .find(|binding| binding.device_id == device)
        else {
            return Ok(Selection {
                binding: None,
                state: View::Uncreated,
                run: None,
            });
        };
        Ok(self.select_desktop_binding(&document, binding).await)
    }

    async fn select_desktop_binding(
        &mut self,
        document: &SessionDocument,
        binding: &DesktopBinding,
    ) -> Selection {
        let view = |state| Selection {
            binding: Some(binding.clone()),
            state,
            run: None,
        };
        let Some(slot) = self.slots.get_mut(&binding.pane_id) else {
            return view(View::Stopped);
        };
        if slot.operator_pending() {
            return view(View::Starting);
        }
        if slot.run_id != Some(binding.run_id) {
            return view(View::Stopped);
        }
        if slot.refresh().await.is_err()
            || slot
                .error
                .is_some_and(|error| matches!(error, "owner_lost" | "cleanup_incomplete"))
        {
            return view(View::Unknown);
        }
        let Some(handle) = &slot.handle else {
            return view(if slot.exit.as_ref().is_some_and(snapshot::complete) {
                View::Stopped
            } else {
                View::Unknown
            });
        };
        if !binding_is_current(document, binding) {
            return view(View::Changed);
        }
        if slot.stop_pending || !handle.accepts_invocation() {
            return view(View::Stopping);
        }
        Selection {
            binding: Some(binding.clone()),
            state: View::Observing,
            run: Some(handle.binding_run()),
        }
    }
}
