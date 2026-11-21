//! Bounded application requests for an exact helper assignment.
use super::{PreviewConnection, ViewerOwner, new_id, viewers::Assignment};
use crate::runtime::{agents, lifecycle::RunSendGate, panes::BindingScope};
use sodashitsu_protocol::web_preview::{
    App, Failure,
    helper::Lease,
    offers,
    preparations::{Job as HelperWork, MAX_REQUESTS, Reply, Request},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

mod offers_state;
pub(in crate::runtime::panes) mod transfer;

const LIFETIME: Duration = Duration::from_secs(25);

pub(in crate::runtime) struct Job<Request> {
    pub(in crate::runtime) request: Request,
    pub(in crate::runtime) admission: Arc<RunSendGate>,
    pub(in crate::runtime) connection: super::super::ConnectionGrant,
    pub(in crate::runtime) attachment: Option<crate::runtime::bridge::realm::WeakActor>,
    pub(in crate::runtime) deadline: Instant,
}

pub(in crate::runtime) type PreparationJob = Job<Request>;
pub(in crate::runtime) type OfferJob = Job<offers::Request>;
pub(in crate::runtime) type ResultReply<Response = Reply> =
    agents::Result<Result<(Response, Option<Proof>), Failure>>;

struct Owners {
    pub(super) requester: PreviewConnection,
    pub(super) viewer: ViewerOwner,
    pub(super) helper: PreviewConnection,
}

impl Owners {
    fn publish<T>(
        &self,
        include_requester: bool,
        effect: impl FnOnce() -> agents::Result<T>,
    ) -> agents::Result<T> {
        if include_requester {
            self.viewer.scope.publish_preview_owners(
                [&self.requester, &self.viewer.connection, &self.helper],
                effect,
            )
        } else {
            self.viewer
                .scope
                .publish_preview_pair(&self.viewer.connection, &self.helper, effect)
        }
    }
}

pub(in crate::runtime) struct Proof {
    owners: Arc<Owners>,
    include_requester: bool,
    helper: Arc<Assignment>,
    preparation: Option<Arc<RunSendGate>>,
    expires: Option<Instant>,
    active: Vec<ActiveEntry>,
    #[cfg(test)]
    pub(in crate::runtime) lease: Lease,
}

struct ActiveEntry {
    requester: Option<PreviewConnection>,
    gate: Arc<RunSendGate>,
    deadline: Instant,
}

impl Proof {
    pub(in crate::runtime) fn scope(&self) -> Arc<BindingScope> {
        self.owners.viewer.scope.clone()
    }

    pub(in crate::runtime) fn publish<T>(
        &self,
        effect: impl FnOnce() -> agents::Result<T>,
    ) -> agents::Result<T> {
        self.publish_at(Instant::now, effect)
    }

    fn publish_at<T>(
        &self,
        clock: impl FnOnce() -> Instant,
        effect: impl FnOnce() -> agents::Result<T>,
    ) -> agents::Result<T> {
        self.publish_with(self.include_requester, self.expires, clock, effect)
    }

    fn publish_with<T>(
        &self,
        include_requester: bool,
        expires: Option<Instant>,
        clock: impl FnOnce() -> Instant,
        effect: impl FnOnce() -> agents::Result<T>,
    ) -> agents::Result<T> {
        let guarded = || {
            let _helper = self
                .helper
                .live
                .lock_open()
                .ok_or(agents::Failure::Changed)?;
            let _entries = self
                .active
                .iter()
                .map(|entry| entry.gate.lock_open().ok_or(agents::Failure::Changed))
                .collect::<agents::Result<Vec<_>>>()?;
            let _preparation = self
                .preparation
                .as_ref()
                .map(|gate| gate.lock_open().ok_or(agents::Failure::Changed))
                .transpose()?;
            let now = clock();
            if now >= self.helper.expires()
                || expires.is_some_and(|expires| now >= expires)
                || self.active.iter().any(|entry| now >= entry.deadline)
            {
                return Err(agents::Failure::Changed);
            }
            effect()
        };
        if self.active.is_empty() {
            return self.owners.publish(include_requester, guarded);
        }
        let mut owners = vec![&self.owners.viewer.connection, &self.owners.helper];
        owners.extend(
            self.active
                .iter()
                .filter_map(|entry| entry.requester.as_ref()),
        );
        self.owners
            .viewer
            .scope
            .publish_preview_group(&owners, guarded)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn shorten_assignment_deadline_for_test(&self, deadline: Instant) {
        self.helper.update_deadline(deadline);
    }

    #[cfg(test)]
    pub(in crate::runtime) fn can_publish_at(&self, time: Instant) -> bool {
        self.publish_at(|| time, || Ok(())).is_ok()
    }

    #[cfg(test)]
    pub(in crate::runtime) fn assert_expiry_after_gates_are_held(&self) {
        let result = self.publish_at(
            || {
                assert!(self.helper.live.locked_for_test());
                if let Some(preparation) = &self.preparation {
                    assert!(preparation.locked_for_test());
                }
                self.expires.unwrap_or_else(|| self.helper.expires())
            },
            || -> agents::Result<()> { panic!("expired preparation was published") },
        );
        assert!(matches!(result, Err(agents::Failure::Changed)));
    }
}

struct Entry<Owner> {
    id: Uuid,
    app: App,
    lease: Lease,
    owner_id: Uuid,
    owner: Owner,
    expires: Instant,
    state: offers_state::Stage,
    live: Arc<RunSendGate>,
}

impl<Owner> Drop for Entry<Owner> {
    fn drop(&mut self) {
        self.live.close();
    }
}

struct Requests<Owner> {
    entries: Vec<Entry<Owner>>,
}

impl<Owner> Default for Requests<Owner> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<Owner> Requests<Owner> {
    fn retain(&mut self, now: Instant, mut keep: impl FnMut(&Entry<Owner>) -> bool) {
        self.entries
            .retain(|entry| entry.deadline() > now && keep(entry));
    }

    pub(super) fn cancel(&mut self, now: Instant, id: Uuid, owner: Uuid) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| {
            !(entry.id == id
                && entry.owner_id == owner
                && !entry.state.accepted()
                && entry.deadline() > now)
        });
        self.entries.len() != before
    }

    pub(super) fn invalidate_app(&mut self, app: Uuid) {
        self.entries.retain(|entry| entry.app.id != app);
    }

    fn reserve(
        &mut self,
        now: Instant,
        app: App,
        lease: Lease,
        owner_id: Uuid,
        owner: Owner,
    ) -> Result<&Entry<Owner>, Failure> {
        self.retain(now, |_| true);
        if self.entries.len() >= MAX_REQUESTS {
            return Err(Failure::Capacity);
        }
        let id = new_id()?;
        self.entries.push(Entry {
            id,
            app,
            lease,
            owner_id,
            owner,
            expires: now + LIFETIME,
            state: offers_state::Stage::Queued,
            live: Arc::default(),
        });
        Ok(self.entries.last().expect("a newly reserved request"))
    }

    fn next(&mut self, now: Instant, lease: Lease) -> Option<&mut Entry<Owner>> {
        self.entries.iter_mut().find(|entry| {
            entry.lease == lease
                && entry.deadline() > now
                && matches!(entry.state, offers_state::Stage::Queued)
        })
    }
}

struct BoundOwners {
    connections: Arc<Owners>,
    helper: Arc<Assignment>,
}

pub(super) struct Registry(Requests<BoundOwners>);

impl Default for Registry {
    fn default() -> Self {
        Self(Requests::default())
    }
}

impl Registry {
    pub(super) fn retain(&mut self, now: Instant) {
        self.0.retain(now, |entry| {
            entry.owner.helper.live.while_open(|| ()).is_some()
                && (entry.state.accepted() || entry.owner.connections.requester.current())
        });
    }

    pub(super) fn invalidate_app(&mut self, app: Uuid) {
        self.0.invalidate_app(app);
    }

    pub(super) fn cancel(&mut self, job: &PreparationJob, request_id: Uuid) -> ResultReply {
        super::super::ConnectionGrant::publish_preview_owners(
            &[(&job.connection, job.attachment.as_ref())],
            || {
                let _permit = admission(job)?;
                let now = request_time(job)?;
                Ok(Ok((
                    Reply::Cancelled(self.0.cancel(now, request_id, job.connection.id())),
                    None,
                )))
            },
        )
        .map_err(agents::runtime)?
    }

    pub(super) fn prepare(
        &mut self,
        job: &PreparationJob,
        app: App,
        current: super::viewers::CurrentHelper<'_, ViewerOwner, PreviewConnection>,
    ) -> ResultReply {
        let owners = Arc::new(Owners {
            requester: PreviewConnection {
                grant: job.connection.clone(),
                actor: job.attachment.clone(),
            },
            viewer: current.viewer.clone(),
            helper: current.owner.clone(),
        });
        closed_owner(owners.publish(true, || {
            let _permit = admission(job)?;
            let _helper = current
                .active
                .assignment
                .live
                .lock_open()
                .ok_or(agents::Failure::Changed)?;
            let now = current_time(job, current.active.assignment.expires())?;
            Ok(self
                .0
                .reserve(
                    now,
                    app,
                    current.active.lease,
                    job.connection.id(),
                    BoundOwners {
                        connections: owners.clone(),
                        helper: current.active.assignment.clone(),
                    },
                )
                .map(|entry| (Reply::Prepared(entry.id), Some(entry.proof(true)))))
        }))
    }

    pub(super) fn work(
        &mut self,
        job: &PreparationJob,
        current: super::viewers::CurrentHelper<'_, ViewerOwner, PreviewConnection>,
    ) -> ResultReply {
        if job.connection.id() != current.owner.grant.id() {
            return Ok(Err(Failure::NotFound));
        }
        let entry = self.0.next(Instant::now(), current.active.lease);
        let Some(entry) = entry else {
            let proof = helper_proof(current);
            let result = proof.owners.publish(false, || {
                let _permit = admission(job)?;
                let _helper = proof
                    .helper
                    .live
                    .lock_open()
                    .ok_or(agents::Failure::Changed)?;
                current_time(job, proof.helper.expires())?;
                Ok(())
            });
            return closed_owner(result.map(|()| Ok((Reply::Work(None), Some(proof)))));
        };
        let owners = entry.owner.connections.clone();
        closed_owner(owners.publish(true, || {
            let _permit = admission(job)?;
            let _helper = current
                .active
                .assignment
                .live
                .lock_open()
                .ok_or(agents::Failure::Changed)?;
            let _preparation = entry.live.lock_open().ok_or(agents::Failure::Changed)?;
            current_time(
                job,
                current.active.assignment.expires().min(entry.deadline()),
            )?;
            entry.state = offers_state::Stage::Taken;
            let reply = Reply::Work(Some(HelperWork {
                request_id: entry.id,
                app: entry.app.clone(),
            }));
            Ok(Ok((reply, Some(entry.proof(true)))))
        }))
    }

    pub(super) fn active(
        &self,
        job: &PreparationJob,
        current: super::viewers::CurrentHelper<'_, ViewerOwner, PreviewConnection>,
    ) -> ResultReply {
        if job.connection.id() != current.owner.grant.id() {
            return Ok(Err(Failure::NotFound));
        }
        let lease = current.active.lease;
        let mut proof = helper_proof(current);
        let mut ids = Vec::new();
        for entry in &self.0.entries {
            if entry.lease != lease || entry.state.offer().is_none() {
                continue;
            }
            let include_requester = !entry.state.accepted();
            if entry.proof(include_requester).publish(|| Ok(())).is_err() {
                continue;
            }
            ids.push(entry.id);
            proof.active.push(ActiveEntry {
                requester: include_requester.then(|| entry.owner.connections.requester.clone()),
                gate: entry.live.clone(),
                deadline: entry.deadline(),
            });
        }
        closed_owner(
            proof
                .publish(|| {
                    let _permit = admission(job)?;
                    request_time(job)?;
                    Ok(())
                })
                .map(|()| Ok((Reply::Active(ids), Some(proof)))),
        )
    }
}

fn helper_proof(
    current: super::viewers::CurrentHelper<'_, ViewerOwner, PreviewConnection>,
) -> Proof {
    Proof {
        owners: Arc::new(Owners {
            requester: current.owner.clone(),
            viewer: current.viewer.clone(),
            helper: current.owner.clone(),
        }),
        include_requester: false,
        helper: current.active.assignment.clone(),
        preparation: None,
        expires: None,
        active: Vec::new(),
        #[cfg(test)]
        lease: current.active.lease,
    }
}

impl Entry<BoundOwners> {
    fn proof(&self, include_requester: bool) -> Proof {
        Proof {
            owners: self.owner.connections.clone(),
            include_requester,
            helper: self.owner.helper.clone(),
            preparation: Some(self.live.clone()),
            expires: Some(self.deadline()),
            active: Vec::new(),
            #[cfg(test)]
            lease: self.lease,
        }
    }
}

fn closed_owner<Response>(result: ResultReply<Response>) -> ResultReply<Response> {
    match result {
        Err(agents::Failure::Unauthorized) => Ok(Err(Failure::NotFound)),
        result => result,
    }
}

fn admission(job: &Job<impl Sized>) -> agents::Result<impl Drop + '_> {
    job.admission.lock_open().ok_or(agents::Failure::Cancelled)
}

fn current_time(job: &Job<impl Sized>, expires: Instant) -> agents::Result<Instant> {
    let now = request_time(job)?;
    if now >= expires {
        return Err(agents::Failure::Changed);
    }
    Ok(now)
}

fn request_time(job: &Job<impl Sized>) -> agents::Result<Instant> {
    let now = Instant::now();
    if now >= job.deadline {
        return Err(agents::Failure::Cancelled);
    }
    Ok(now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::web_preview::{Name, State, Target};
    use std::num::NonZeroU16;

    fn id(i: u128) -> Uuid {
        Uuid::from_u128(i)
    }

    fn sample(app: u128) -> App {
        App {
            id: id(app),
            generation: id(app + 10),
            target: Target {
                workspace_id: id(1),
                pane_id: id(2),
                run_id: id(3),
            },
            name: Name::parse("fixture").unwrap(),
            port: NonZeroU16::new(5173).unwrap(),
            state: State::Registered,
        }
    }

    #[test]
    fn preview_preparations_keep_acquired_slots_until_the_exact_deadline() {
        let mut pending = Requests::default();
        let now = Instant::now();
        let assigned = Lease {
            viewer_id: id(4),
            helper_id: id(5),
        };
        let different = Lease {
            viewer_id: assigned.viewer_id,
            helper_id: id(6),
        };
        let app = sample(7);
        let requester = id(8);
        let first = pending
            .reserve(now, app.clone(), assigned, requester, ())
            .unwrap();
        let first_id = first.id;
        let proof = first.live.clone();
        assert!(pending.next(now, different).is_none());
        let retrieved = pending.next(now, assigned).unwrap();
        assert_eq!(retrieved.id, first_id);
        retrieved.state = offers_state::Stage::Taken;
        assert!(pending.next(now, assigned).is_none());
        assert!(!pending.cancel(now, first_id, id(99)));
        for _ in 1..MAX_REQUESTS {
            pending
                .reserve(now, app.clone(), different, requester, ())
                .unwrap();
        }
        let last = now + LIFETIME - Duration::from_millis(1);
        pending.retain(last, |_| true);
        assert!(matches!(
            pending.reserve(last, app.clone(), assigned, requester, ()),
            Err(Failure::Capacity)
        ));
        assert!(proof.while_open(|| ()).is_some());
        let boundary = now + LIFETIME;
        assert!(pending.next(boundary, different).is_none());
        pending.retain(boundary, |_| true);
        assert!(proof.while_open(|| ()).is_none());
        let replacement = pending
            .reserve(boundary, app, assigned, requester, ())
            .unwrap();
        assert_ne!(replacement.id, first_id);
    }

    #[test]
    fn preview_preparations_cancel_and_candidate_changes_revoke_only_the_named_work() {
        let mut pending = Requests::default();
        let now = Instant::now();
        let lease = Lease {
            viewer_id: id(4),
            helper_id: id(5),
        };
        let owner = id(8);
        let record = pending.reserve(now, sample(1), lease, owner, ()).unwrap();
        let (cancelled, cancelled_proof) = (record.id, record.live.clone());
        let record = pending.reserve(now, sample(2), lease, owner, ()).unwrap();
        let changed = record.live.clone();
        let record = pending.reserve(now, sample(3), lease, owner, ()).unwrap();
        let preserved = record.live.clone();
        assert!(pending.cancel(now, cancelled, owner));
        assert!(!pending.cancel(now, cancelled, owner));
        pending.invalidate_app(id(2));
        assert!(cancelled_proof.while_open(|| ()).is_none());
        assert!(changed.while_open(|| ()).is_none());
        assert!(preserved.while_open(|| ()).is_some());
        assert_eq!(pending.next(now, lease).unwrap().app.id, id(3));
    }
}
