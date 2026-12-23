#[cfg(target_os = "linux")]
use super::agent;
use super::{Change, Job, Receipt, command, core_error, new_id, now, store::Store};
#[cfg(target_os = "linux")]
use crate::runtime::panes::{PromptScope, ScheduledTarget};
use crate::runtime::{
    Error, Result,
    caller::CallerGrant,
    lifecycle::{Clients, Status},
    panes::Hub,
};
use sodashitsu_persist::operation::Cancellation;
use sodashitsu_schedules::{
    ACTIVE_LIMIT, Action, Completion, Document, Id, StartMode, Started, UtcMillis,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{sync::mpsc, task::JoinSet};

const TARGET_LOOKUP_TIME: Duration = Duration::from_secs(2);
type Outcome = (Id, Result<Completion>);

struct Active {
    job: Id,
    cancellation: Cancel,
}

enum Cancel {
    Command(Cancellation),
    #[cfg(target_os = "linux")]
    Agent(Arc<PromptScope>),
}

impl Cancel {
    fn cancel(&self) {
        match self {
            Self::Command(command) => {
                command.cancel();
            }
            #[cfg(target_os = "linux")]
            Self::Agent(scope) => scope.revoke_scheduled(),
        }
    }
}

pub(in crate::runtime) struct Owner {
    store: Store,
    clients: Arc<Clients>,
    receiver: mpsc::Receiver<Job>,
    panes: Arc<Hub>,
    commands: command::Commands,
    active: BTreeMap<Id, Active>,
    children: JoinSet<Outcome>,
}

impl Owner {
    pub(super) fn new(
        store: Store,
        panes: Arc<Hub>,
        clients: Arc<Clients>,
        receiver: mpsc::Receiver<Job>,
    ) -> Result<Self> {
        let commands = command::Commands::new(panes.source(), clients.clone())?;
        Ok(Self {
            store,
            clients,
            receiver,
            panes,
            commands,
            active: BTreeMap::new(),
            children: JoinSet::new(),
        })
    }

    pub(in crate::runtime) async fn run(mut self) -> Result<()> {
        let outcome = self.serve().await;
        if outcome.is_err() {
            self.clients.fault();
        }
        let drained = self.drain().await;
        outcome.and(drained)
    }

    async fn serve(&mut self) -> Result<()> {
        let mut status = self.clients.subscribe();
        let mut capacity_blocked = BTreeSet::new();
        let mut revision = self.store.snapshot().revision();
        while self.clients.status() == Status::Running {
            let document = self.store.snapshot();
            if document.revision() != revision {
                capacity_blocked.clear();
                revision = document.revision();
            }
            let candidate = self.next(&document, &capacity_blocked);
            drop(document);
            let clock = now()?;
            tokio::select! {
                biased;
                _ = status.changed() => {},
                outcome = self.children.join_next(), if !self.children.is_empty() => {
                    let completion = outcome.ok_or(Error::Internal)?
                        .map_err(|_| Error::ShutdownIncomplete)?;
                    self.finished(completion).await?;
                }
                _ = wait_for(candidate, clock) => {
                    if let Some((_, id)) = candidate {
                        match self.claim(id, StartMode::Scheduled, None).await {
                            Ok(_) | Err(Error::Closed) => {},
                            // Another job's history may still fit. Reconsider
                            // this candidate only when the document changes.
                            Err(Error::ResourceLimit) => { capacity_blocked.insert(id); }
                            Err(error) => return Err(error),
                        }
                    }
                }
                Some(job) = self.receiver.recv() => {
                    let result = self.change(job.change, &job.caller).await;
                    let failed_cleanup = matches!(result, Err(Error::ShutdownIncomplete));
                    let _ = job.reply.send(result);
                    if failed_cleanup {
                        return Err(Error::ShutdownIncomplete);
                    }
                }
            }
        }
        Ok(())
    }

    fn next(
        &self,
        document: &Document,
        capacity_blocked: &BTreeSet<Id>,
    ) -> Option<(UtcMillis, Id)> {
        if self.active.len() >= ACTIVE_LIMIT {
            return None;
        }
        document
            .jobs()
            .filter_map(|job| {
                if capacity_blocked.contains(&job.id())
                    || self.active.values().any(|active| active.job == job.id())
                {
                    return None;
                }
                job.next_ms().map(|at| (at, job.id()))
            })
            .min()
    }

    async fn change(&mut self, change: Change, caller: &CallerGrant) -> Result<Receipt> {
        if !caller.belongs_to(&self.clients) || !caller.owner_current() {
            return Err(Error::Unauthorized);
        }
        let current = self.store.snapshot();
        let clock = now()?;
        let (id, document) = match change {
            Change::Save(id, draft) => {
                match draft.action() {
                    Action::Command { workspace_id, .. } => {
                        self.commands.location(*workspace_id)?;
                    }
                    Action::Agent { pane_id, .. } => {
                        #[cfg(target_os = "linux")]
                        self.panes.check_schedule_pane(pane_id.uuid())?;
                        #[cfg(not(target_os = "linux"))]
                        {
                            let _ = pane_id;
                            return Err(Error::Unsupported);
                        }
                    }
                }
                match id {
                    Some(id) => (id, current.update(id, draft, clock)),
                    None => {
                        let id = new_id()?;
                        (id, current.insert(id, draft, clock))
                    }
                }
            }
            Change::Remove(id) => (id, current.remove(id)),
            Change::Run(id) => {
                return self
                    .claim(id, StartMode::Manual, Some(caller))
                    .await?
                    .ok_or(Error::Internal);
            }
        };
        let document = document.map_err(core_error)?;
        let revision = document.revision();
        self.store.publish(document).await?;
        Ok(Receipt { id, revision })
    }

    async fn claim(
        &mut self,
        id: Id,
        mode: StartMode,
        caller: Option<&CallerGrant>,
    ) -> Result<Option<Receipt>> {
        let clock = now()?;
        let current = self.store.snapshot();
        let Some(started) = current
            .start(id, new_id()?, mode, clock)
            .map_err(core_error)?
        else {
            return Ok(None);
        };
        let draft = current.job(id).ok_or(Error::Internal)?.draft();
        let receipt = match draft.action() {
            Action::Command { workspace_id, .. } => {
                let target = match self.commands.location(*workspace_id) {
                    Err(error) if mode == StartMode::Manual => return Err(error),
                    Err(error) => Err(error),
                    Ok(location) => self.commands.pin(location).await,
                };
                self.check_allocation(caller)?;
                self.start_command(started, target).await?
            }
            Action::Agent { pane_id, .. } => {
                #[cfg(target_os = "linux")]
                {
                    let deadline = Instant::now() + draft.timeout();
                    let lookup_deadline = deadline.min(Instant::now() + TARGET_LOOKUP_TIME);
                    let target = self
                        .panes
                        .scheduled_prompt_target(pane_id.uuid(), lookup_deadline)
                        .await;
                    self.check_allocation(caller)?;
                    self.start_agent(started, target, deadline).await?
                }
                #[cfg(not(target_os = "linux"))]
                {
                    let _ = pane_id;
                    self.check_allocation(caller)?;
                    let stored = self.store.publish_agent(started).await?;
                    let id = stored.id();
                    let revision = self.store.snapshot().revision();
                    self.record(id, command::failed("エージェント予約実行は準備中です"))
                        .await?;
                    Receipt { id, revision }
                }
            }
        };
        Ok(Some(receipt))
    }

    fn check_allocation(&self, caller: Option<&CallerGrant>) -> Result<()> {
        if self.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        if caller.is_some_and(|caller| !caller.owner_current()) {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }

    async fn start_command(
        &mut self,
        started: Started,
        target: Result<command::Target>,
    ) -> Result<Receipt> {
        let (document, run) = started.into_parts();
        let job = run.job_id();
        let id = run.id();
        let revision = document.revision();
        self.store.publish(document).await?;
        if self.clients.status() != Status::Running {
            self.record(id, stopped()).await?;
        } else if let Ok(target) = target {
            let workspace = target.workspace();
            let epoch = target.epoch();
            match self.commands.start(run, target) {
                Ok(execution) => {
                    let cancellation = Cancel::Command(execution.control());
                    let completion = self.commands.wait(execution, workspace, epoch);
                    self.children
                        .spawn(async move { (id, command::completed(completion.await)) });
                    self.active.insert(id, Active { job, cancellation });
                }
                Err(error) => self.record(id, command::completed(Err(error))?).await?,
            }
        } else {
            self.record(id, command::failed("実行する作業先が見つかりません"))
                .await?;
        }
        Ok(Receipt { id, revision })
    }

    #[cfg(target_os = "linux")]
    async fn start_agent(
        &mut self,
        started: Started,
        target: Result<ScheduledTarget>,
        deadline: Instant,
    ) -> Result<Receipt> {
        let stored = self.store.publish_agent(started).await?;
        let job = stored.job_id();
        let id = stored.id();
        let revision = self.store.snapshot().revision();
        if self.clients.status() != Status::Running {
            self.record(id, stopped()).await?;
        } else if Instant::now() >= deadline {
            self.record(id, command::interrupted(String::new(), "実行期限"))
                .await?;
        } else if let Ok(target) = target {
            let scope = PromptScope::scheduled(target, stored, deadline)?;
            let cancellation = Cancel::Agent(scope.clone());
            let panes = self.panes.clone();
            self.children
                .spawn(async move { (id, Ok(agent::run(panes, scope, deadline).await)) });
            self.active.insert(id, Active { job, cancellation });
        } else {
            self.record(id, command::failed("現在のエージェントが見つかりません"))
                .await?;
        }
        Ok(Receipt { id, revision })
    }

    async fn record(&mut self, id: Id, result: Completion) -> Result<()> {
        let document = self
            .store
            .snapshot()
            .finish(id, result, now()?)
            .map_err(core_error)?;
        self.store.publish(document).await
    }

    async fn finished(&mut self, (id, result): Outcome) -> Result<()> {
        self.active.remove(&id).ok_or(Error::Internal)?;
        self.record(id, result?).await
    }

    async fn drain(&mut self) -> Result<()> {
        self.receiver.close();
        for active in self.active.values() {
            active.cancellation.cancel();
        }
        let mut failed = false;
        while let Some(outcome) = self.children.join_next().await {
            let Ok((id, result)) = outcome else {
                failed = true;
                continue;
            };
            self.active.remove(&id);
            match result {
                Ok(completion) if self.clients.status() != Status::Fault => {
                    if self.record(id, completion).await.is_err() {
                        failed = true;
                    }
                }
                Ok(_) => {}
                Err(_) => failed = true,
            }
        }
        if failed {
            Err(Error::ShutdownIncomplete)
        } else {
            Ok(())
        }
    }
}

fn stopped() -> Completion {
    command::interrupted(String::new(), "サーバーの停止")
}

async fn wait_for(candidate: Option<(UtcMillis, Id)>, current: UtcMillis) {
    if let Some((at, _)) = candidate {
        let ms = at.value().saturating_sub(current.value()).min(60_000);
        // Once due, return ready in this select turn. A new zero-length
        // Tokio sleep can still wait on the timer driver and lose to the queue.
        if ms != 0 {
            tokio::time::sleep(Duration::from_millis(ms)).await;
        }
    } else {
        std::future::pending().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn due_automatic_job_wins_over_the_continuously_ready_request_queue() {
        let at = UtcMillis::new(100).unwrap();
        let clock = UtcMillis::new(101).unwrap();
        let candidate = Some((at, new_id().unwrap()));
        let (send, mut receive) = mpsc::channel(1);
        let mut automatic = 0;
        for _ in 0..64 {
            send.try_send(()).unwrap();
            tokio::select! {
                biased;
                () = wait_for(candidate, clock) => {
                    automatic += 1;
                    receive.try_recv().unwrap();
                }
                request = receive.recv() => { request.unwrap(); }
            }
            tokio::task::yield_now().await;
        }
        assert_eq!(automatic, 64);
    }
}
