//! Terminal-file discovery and short-lived, owner-bound intents.
mod download;
mod lookup;
mod opener;
use crate::runtime::{
    agents, bridge::realm::WeakActor, caller::CallerGrant, lifecycle::ConnectionGrant,
    panes::BindingScope,
};
pub(in crate::runtime) use lookup::Resolved;
use sodashitsu_persist::operation::{Cancellation, OperationPool, Outcome};
use sodashitsu_protocol::terminal_files::{Candidate, Locality, Purpose, Target};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use uuid::Uuid;

const LOOKUP: Duration = Duration::from_secs(5);
const PREPARED: Duration = Duration::from_secs(30);
const TERMINAL: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub(super) struct Owner {
    pub caller: CallerGrant,
    pub connection: ConnectionGrant,
    pub actor: Option<WeakActor>,
    pub scope: BindingScope,
    pub target: Target,
}
impl Owner {
    fn publish<T>(&self, f: impl FnOnce() -> agents::Result<T>) -> agents::Result<T> {
        self.scope
            .publish_run(&self.connection, self.actor.as_ref(), f)
    }
    fn same(&self, other: &Self) -> bool {
        self.target == other.target
            && self.connection.id() == other.connection.id()
            && self.caller.owner() == other.caller.owner()
    }
}
struct Record {
    id: Uuid,
    owner: Owner,
    candidate: Candidate,
    resolved: Resolved,
    purpose: Purpose,
    locality: Locality,
    until: Instant,
}
#[derive(Clone, PartialEq, Eq)]
struct OwnerKey {
    target: Target,
    connection: Uuid,
    verifier: crate::auth::Verifier,
}
impl OwnerKey {
    fn of(owner: &Owner) -> Self {
        Self {
            target: owner.target.clone(),
            connection: owner.connection.id(),
            verifier: owner.caller.owner(),
        }
    }
}
struct Accepted {
    id: Uuid,
    key: OwnerKey,
    progress: AcceptedProgress,
}
enum AcceptedProgress {
    Open(Arc<opener::Progress>),
    Download(Arc<crate::runtime::transport::terminal_file::Guard>),
}
impl AcceptedProgress {
    fn current(&self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Open(p) => p.current(),
            Self::Download(g) => g.snapshot(),
        }
    }
    fn cancel_download(&self) {
        if let Self::Download(g) = self {
            g.cancel();
        }
    }
}
struct Ended {
    id: Uuid,
    target: Target,
    connection: Uuid,
    verifier: crate::auth::Verifier,
    state: &'static str,
    code: Option<&'static str>,
    until: Instant,
}
#[derive(Default)]
struct Records {
    active: VecDeque<Record>,
    accepted: VecDeque<Accepted>,
    ended: VecDeque<Ended>,
}
impl Records {
    fn missing(&self, owner: &Owner, id: Uuid) -> &'static str {
        if self.ended.iter().any(|r| {
            r.id == id
                && r.target == owner.target
                && r.connection == owner.connection.id()
                && r.verifier == owner.caller.owner()
                && r.state == "expired"
        }) {
            "expired"
        } else {
            "not_found"
        }
    }
    fn terminal(&mut self, r: Record, state: &'static str, now: Instant) {
        self.push_end(r.id, OwnerKey::of(&r.owner), state, None, now);
    }
    fn push_end(
        &mut self,
        id: Uuid,
        key: OwnerKey,
        state: &'static str,
        code: Option<&'static str>,
        now: Instant,
    ) {
        let ws = key.connection;
        while self.ended.len() >= 64
            || self.ended.iter().filter(|e| e.connection == ws).count() >= 8
        {
            let i = if self.ended.iter().filter(|e| e.connection == ws).count() >= 8 {
                self.ended.iter().position(|e| e.connection == ws).unwrap()
            } else {
                0
            };
            self.ended.remove(i);
        }
        self.ended.push_back(Ended {
            id,
            target: key.target,
            connection: ws,
            verifier: key.verifier,
            state,
            code,
            until: now + TERMINAL,
        });
    }
    fn settle(&mut self, now: Instant) {
        let mut i = 0;
        while i < self.accepted.len() {
            let (state, code) = self.accepted[i].progress.current();
            if state != "accepted" {
                let accepted = self.accepted.remove(i).unwrap();
                self.push_end(accepted.id, accepted.key, state, code, now);
            } else {
                i += 1;
            }
        }
    }
    fn expire(&mut self, now: Instant) {
        self.settle(now);
        self.ended.retain(|r| r.until > now);
        let mut i = 0;
        while i < self.active.len() {
            if self.active[i].until <= now {
                let r = self.active.remove(i).unwrap();
                self.terminal(r, "expired", now);
            } else {
                i += 1;
            }
        }
    }
}
pub(super) struct Service {
    pool: OperationPool,
    pub io: Arc<sodashitsu_artifacts::IoOwner>,
    records: Mutex<Records>,
    running: Mutex<Vec<(Uuid, Cancellation)>>,
    stopping: AtomicBool,
    opener: opener::Opener,
    downloads: Arc<tokio::sync::Semaphore>,
}
impl Service {
    pub fn new() -> Result<Arc<Self>, crate::runtime::Error> {
        Ok(Arc::new(Self {
            pool: OperationPool::with_limit(2).map_err(|_| crate::runtime::Error::Internal)?,
            io: sodashitsu_artifacts::IoOwner::new()
                .map_err(|_| crate::runtime::Error::Internal)?,
            records: Mutex::new(Records::default()),
            running: Mutex::new(Vec::new()),
            stopping: AtomicBool::new(false),
            opener: opener::Opener::new(),
            downloads: Arc::new(tokio::sync::Semaphore::new(4)),
        }))
    }
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::Release);
        self.opener.stop();
        if let Ok(mut records) = self.records.lock() {
            records.active.clear();
            for accepted in &records.accepted {
                accepted.progress.cancel_download();
            }
        }
        if let Ok(running) = self.running.lock() {
            for (_, cancel) in running.iter() {
                cancel.cancel();
            }
        }
        self.io.stop();
    }
    pub fn prune(&self) {
        let owners = if let Ok(mut records) = self.records.lock() {
            records.expire(Instant::now());
            records
                .active
                .iter()
                .map(|r| (r.id, r.owner.clone()))
                .collect::<Vec<_>>()
        } else {
            return;
        };
        let invalid: Vec<_> = owners
            .into_iter()
            .filter_map(|(id, owner)| owner.publish(|| Ok(())).err().map(|_| id))
            .collect();
        if let Ok(mut records) = self.records.lock() {
            records.active.retain(|r| !invalid.contains(&r.id));
        }
    }
    pub async fn shutdown(&self) -> Result<(), crate::runtime::Error> {
        self.stop();
        while self.pool.in_flight() != 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        self.io
            .shutdown()
            .await
            .map_err(|_| crate::runtime::Error::ShutdownIncomplete)
    }
    pub async fn lookup(
        &self,
        owner: &Owner,
        candidates: Vec<Candidate>,
    ) -> Result<Vec<Result<Resolved, &'static str>>, &'static str> {
        if self.stopping.load(Ordering::Acquire) {
            return Err("unavailable");
        }
        owner.publish(|| Ok(())).map_err(|_| "changed")?;
        let probe = owner.scope.directory_probe();
        let (operation, id) = {
            let mut running = self.running.lock().map_err(|_| "unavailable")?;
            if self.stopping.load(Ordering::Acquire) {
                return Err("unavailable");
            }
            let operation = self
                .pool
                .start(LOOKUP, move |context| {
                    context.ensure_live()?;
                    let deadline = context.deadline();
                    let cwd = probe.working_directory(deadline).ok();
                    #[cfg(unix)]
                    let home = nix::unistd::User::from_uid(nix::unistd::getuid())
                        .ok()
                        .flatten()
                        .map(|u| u.dir);
                    #[cfg(not(unix))]
                    let home = std::env::var_os("USERPROFILE")
                        .or_else(|| std::env::var_os("HOME"))
                        .map(std::path::PathBuf::from);
                    #[cfg(unix)]
                    let host = nix::unistd::gethostname()
                        .ok()
                        .and_then(|h| h.into_string().ok())
                        .unwrap_or_default();
                    #[cfg(not(unix))]
                    let host = std::env::var("COMPUTERNAME").unwrap_or_default();
                    let mut results = Vec::with_capacity(candidates.len());
                    for candidate in &candidates {
                        context.ensure_live()?;
                        results.push(lookup::resolve(
                            candidate,
                            cwd.as_deref(),
                            home.as_deref(),
                            host.trim(),
                            deadline,
                        ));
                        context.ensure_live()?;
                    }
                    Ok(results)
                })
                .map_err(|_| "busy")?;
            let id = Uuid::new_v4();
            running.push((id, operation.cancellation()));
            (operation, id)
        };
        let _guard = RunningGuard { service: self, id };
        let result = match operation.wait().await {
            Outcome::Finished(Ok(v)) => v,
            Outcome::TimedOut(_) => return Err("timeout"),
            _ => return Err("unavailable"),
        };
        owner.publish(|| Ok(())).map_err(|_| "changed")?;
        Ok(result)
    }
    pub fn prepare(
        &self,
        owner: Owner,
        candidate: Candidate,
        resolved: Resolved,
        purpose: Purpose,
        locality: Locality,
    ) -> Result<Uuid, &'static str> {
        owner.publish(|| Ok(())).map_err(|_| "changed")?;
        if purpose == Purpose::Download {
            if !resolved.file {
                return Err("unsupported_kind");
            }
            if resolved.size > 256 * 1024 * 1024 {
                return Err("size_limit");
            }
        }
        owner
            .publish(|| {
                let mut records = self.records.lock().map_err(|_| agents::Failure::Internal)?;
                if self.stopping.load(Ordering::Acquire) {
                    return Err(agents::Failure::Cancelled);
                }
                let now = Instant::now();
                records.expire(now);
                if records.active.len() + records.accepted.len() >= 64
                    || records
                        .accepted
                        .iter()
                        .filter(|r| r.key.connection == owner.connection.id())
                        .count()
                        + records
                            .active
                            .iter()
                            .filter(|r| r.owner.connection.id() == owner.connection.id())
                            .count()
                        >= 8
                {
                    return Err(agents::Failure::Busy);
                }
                let id = Uuid::new_v4();
                records.active.push_back(Record {
                    id,
                    owner: owner.clone(),
                    candidate,
                    resolved,
                    purpose,
                    locality,
                    until: now + PREPARED,
                });
                Ok(id)
            })
            .map_err(|e| {
                if e == agents::Failure::Busy {
                    "busy"
                } else {
                    "changed"
                }
            })
    }
    fn fail_prepared(&self, owner: &Owner, id: Uuid, code: &'static str) {
        let _ = owner.publish(|| {
            let mut records = self.records.lock().map_err(|_| agents::Failure::Internal)?;
            records.expire(Instant::now());
            if let Some(i) = records
                .active
                .iter()
                .position(|r| r.id == id && r.owner.same(owner))
            {
                let record = records.active.remove(i).unwrap();
                records.push_end(
                    id,
                    OwnerKey::of(&record.owner),
                    "failed",
                    Some(code),
                    Instant::now(),
                );
            }
            Ok(())
        });
    }
    #[cfg(test)]
    pub(in crate::runtime) fn expire_for_test(&self, id: Uuid) {
        let mut records = self.records.lock().unwrap();
        records
            .active
            .iter_mut()
            .find(|r| r.id == id)
            .unwrap()
            .until = Instant::now() - Duration::from_millis(1);
    }
    pub(in crate::runtime) fn expired_download_identity(
        &self,
        secret: &crate::auth::Secret,
        id: Uuid,
    ) -> Option<(Target, Uuid)> {
        let mut records = self.records.lock().ok()?;
        records.expire(Instant::now());
        let verifier = crate::auth::verifier(secret);
        records
            .ended
            .iter()
            .find(|r| r.id == id && r.verifier == verifier && r.state == "expired")
            .map(|r| (r.target.clone(), r.connection))
    }
    pub fn status(
        &self,
        owner: &Owner,
        id: Uuid,
        cancel: bool,
    ) -> Result<(&'static str, Option<&'static str>), &'static str> {
        owner
            .publish(|| {
                let mut records = self.records.lock().map_err(|_| agents::Failure::Internal)?;
                let now = Instant::now();
                records.expire(now);
                if let Some(i) = records
                    .active
                    .iter()
                    .position(|r| r.id == id && r.owner.same(owner))
                {
                    if cancel {
                        let r = records.active.remove(i).unwrap();
                        records.terminal(r, "cancelled", now);
                        return Ok(("cancelled", None));
                    }
                    return Ok(("prepared", None));
                }
                if let Some(r) = records
                    .accepted
                    .iter()
                    .find(|r| r.id == id && r.key == OwnerKey::of(owner))
                {
                    if cancel {
                        r.progress.cancel_download();
                    }
                    return Ok(r.progress.current());
                }
                records
                    .ended
                    .iter()
                    .find(|r| {
                        r.id == id
                            && r.target == owner.target
                            && r.connection == owner.connection.id()
                            && r.verifier == owner.caller.owner()
                    })
                    .map(|r| (r.state, r.code))
                    .ok_or(agents::Failure::NotFound)
            })
            .map_err(|e| {
                if e == agents::Failure::NotFound {
                    "not_found"
                } else {
                    "changed"
                }
            })
    }
}

struct RunningGuard<'a> {
    service: &'a Service,
    id: Uuid,
}
impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut running) = self.service.running.lock() {
            running.retain(|(id, _)| *id != self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[tokio::test]
    async fn cancelled_lookup_retains_its_slot_until_worker_really_finishes() {
        let service = Service::new().unwrap();
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let first = service
            .pool
            .start(LOOKUP, move |ctx| {
                started_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                ctx.ensure_live()?;
                Ok(())
            })
            .unwrap();
        started_rx.recv().unwrap();
        let id = Uuid::new_v4();
        service
            .running
            .lock()
            .unwrap()
            .push((id, first.cancellation()));
        let (second_started_tx, second_started_rx) = mpsc::channel();
        let (second_release_tx, second_release_rx) = mpsc::channel();
        let second = service
            .pool
            .start(LOOKUP, move |ctx| {
                second_started_tx.send(()).unwrap();
                second_release_rx.recv().unwrap();
                ctx.ensure_live()?;
                Ok(())
            })
            .unwrap();
        second_started_rx.recv().unwrap();
        assert!(service.pool.start(LOOKUP, |_| Ok(())).is_err());
        service.stop();
        drop(first);
        drop(second);
        assert!(service.pool.in_flight() >= 1);
        let wait = {
            let service = service.clone();
            tokio::spawn(async move { service.shutdown().await })
        };
        tokio::task::yield_now().await;
        assert!(!wait.is_finished());
        release_tx.send(()).unwrap();
        second_release_tx.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(2), wait)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(service.pool.in_flight(), 0);
        assert!(service.io.resources().closed);
    }
}
