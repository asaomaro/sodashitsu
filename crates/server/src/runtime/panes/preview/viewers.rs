//! Short-lived permissions owned by the browser connection and pane run.
use super::{
    super::super::{
        bridge::realm::WeakActor,
        http::preview_origin::PreviewOrigin,
        lifecycle::{ConnectionGrant, RunSendGate},
    },
    new_id,
};
use sodashitsu_protocol::web_preview::controller::ViewerBinding;
use sodashitsu_protocol::web_preview::{
    Failure, Target,
    helper::{Lease, Request as HelperRequest},
    viewers::{MAX_VIEWERS, Method, Request, Response, Viewer},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio::sync::watch;
use uuid::Uuid;

const LIFETIME: Duration = Duration::from_secs(90);
const HELPER_LIFETIME: Duration = Duration::from_secs(30);
const ADOPTED_BINDINGS_PER_REALM: usize = MAX_VIEWERS * 2;

struct Entry<Owner, HelperOwner> {
    id: Uuid,
    owner_id: Uuid,
    owner: Owner,
    target: Target,
    view_id: Uuid,
    binding: Option<ViewerBinding>,
    expires: Instant,
    viewing: Arc<Assignment>,
    helper: Option<Helper<HelperOwner>>,
}

impl<Owner, HelperOwner> Drop for Entry<Owner, HelperOwner> {
    fn drop(&mut self) {
        self.viewing.live.close();
    }
}

struct Helper<Owner> {
    id: Uuid,
    owner_id: Uuid,
    owner: Owner,
    expires: Instant,
    assignment: Arc<Assignment>,
}

impl<Owner> Drop for Helper<Owner> {
    fn drop(&mut self) {
        self.assignment.live.close();
    }
}

pub(super) struct Assignment {
    pub(super) live: RunSendGate,
    deadline: watch::Sender<Instant>,
}

impl Assignment {
    fn new(deadline: Instant) -> Self {
        Self {
            live: RunSendGate::default(),
            deadline: watch::channel(deadline).0,
        }
    }

    pub(super) fn expires(&self) -> Instant {
        *self.deadline.borrow()
    }

    pub(super) fn update_deadline(&self, deadline: Instant) {
        self.deadline.send_replace(deadline);
    }

    pub(super) fn deadlines(&self) -> watch::Receiver<Instant> {
        self.deadline.subscribe()
    }
    pub(super) fn lock_current(&self) -> Option<impl Drop + '_> {
        let locked = self.live.lock_open()?;
        (Instant::now() < self.expires()).then_some(locked)
    }

    fn renew_viewing(&self, now: Instant, deadline: Instant) -> bool {
        self.live
            .while_open(|| {
                if now.max(Instant::now()) >= self.expires() {
                    return false;
                }
                self.update_deadline(deadline);
                true
            })
            .unwrap_or(false)
    }

    pub(super) async fn ended(&self) {
        let mut deadlines = self.deadlines();
        loop {
            let until = *deadlines.borrow_and_update();
            tokio::select! {
                biased;
                _ = self.live.ended() => return,
                change = deadlines.changed() => if change.is_err() { return; },
                _ = tokio::time::sleep_until(until.into()) => return,
            }
        }
    }
}

pub(super) struct ActiveHelper {
    pub(super) lease: Lease,
    pub(super) assignment: Arc<Assignment>,
}

pub(super) struct CurrentHelper<'a, Viewer, Owner> {
    pub(super) viewer: &'a Viewer,
    pub(super) owner: &'a Owner,
    pub(super) active: ActiveHelper,
}

pub(super) struct AdoptionOwner {
    pub realm: WeakActor,
    pub connection: ConnectionGrant,
    pub origin: PreviewOrigin,
}

struct AdoptedBinding {
    owner: AdoptionOwner,
    binding: ViewerBinding,
    view: Uuid,
    viewer: Uuid,
    until: Instant,
}

pub(super) struct Viewers<Owner, HelperOwner>(Vec<Entry<Owner, HelperOwner>>, Vec<AdoptedBinding>);

impl<Owner, HelperOwner> Default for Viewers<Owner, HelperOwner> {
    fn default() -> Self {
        Self(Vec::new(), Vec::new())
    }
}

impl<Owner, HelperOwner> Viewers<Owner, HelperOwner> {
    #[cfg(test)]
    fn apply(
        &mut self,
        now: Instant,
        owner_id: Uuid,
        owner: Owner,
        request: Request,
    ) -> Result<Response, Failure> {
        self.apply_with_realm(now, owner_id, owner, request, None)
    }

    pub(super) fn retire_adoptions(&mut self, now: Instant) {
        self.1
            .retain(|entry| entry.until > now && entry.owner.realm.current());
    }

    pub(super) fn apply_with_realm(
        &mut self,
        now: Instant,
        owner_id: Uuid,
        owner: Owner,
        request: Request,
        adoption_owner: Option<AdoptionOwner>,
    ) -> Result<Response, Failure> {
        let index = self.0.iter().position(|entry| {
            entry.owner_id == owner_id && entry.view_id == request.view_id && entry.expires > now
        });
        if let Some(id) = request.expected_viewer
            && !index.is_some_and(|index| self.0[index].id == id)
        {
            return Err(Failure::NotFound);
        }
        if let Some(index) = index
            && self.0[index].target != request.target
        {
            return Err(Failure::Changed);
        }
        if let (Some(index), Some(expected)) = (index, request.binding)
            && !self.0[index]
                .binding
                .is_some_and(|binding| bool::from(binding.bytes().ct_eq(expected.bytes())))
        {
            return Err(Failure::Changed);
        }
        match (request.method, index) {
            (Method::Unwatch, index) => {
                if let Some(index) = index {
                    self.0.remove(index);
                }
                Ok(Response::Unwatched(index.is_some()))
            }
            (Method::Watch, Some(index)) => {
                let entry = &mut self.0[index];
                let expires = now + LIFETIME;
                if !entry.viewing.renew_viewing(now, expires) {
                    return Err(Failure::Changed);
                }
                if let (Some(binding), Some(owner)) = (entry.binding, adoption_owner)
                    && let Some(adopted) = self.1.iter_mut().find(|adopted| {
                        adopted.owner.realm.same_realm(&owner.realm)
                            && bool::from(adopted.binding.bytes().ct_eq(binding.bytes()))
                    })
                {
                    adopted.until = expires + LIFETIME;
                }
                entry.owner = owner;
                entry.expires = expires;
                if let Some(helper) = &entry.helper {
                    helper
                        .assignment
                        .update_deadline(helper.expires.min(entry.expires));
                }
                Ok(Response::Watching {
                    viewer_id: entry.id,
                    helper_connected: entry
                        .helper
                        .as_ref()
                        .is_some_and(|helper| helper.expires > now),
                })
            }
            (Method::Watch, None) => {
                self.0.retain(|entry| entry.expires > now);
                if self.0.len() >= MAX_VIEWERS {
                    return Err(Failure::Capacity);
                }
                let adoption = match (request.binding, adoption_owner) {
                    (Some(binding), Some(owner)) => {
                        self.1.retain(|adopted| adopted.until > now);
                        let local = self
                            .1
                            .iter()
                            .filter(|adopted| adopted.owner.realm.same_realm(&owner.realm));
                        if local.clone().any(|adopted| {
                            bool::from(adopted.binding.bytes().ct_eq(binding.bytes()))
                        }) {
                            return Err(Failure::Changed);
                        }
                        if local.count() >= ADOPTED_BINDINGS_PER_REALM {
                            return Err(Failure::Capacity);
                        }
                        Some((owner, binding))
                    }
                    (Some(_), None) => return Err(Failure::NotFound),
                    (None, _) => None,
                };
                let id = new_id()?;
                if let Some((owner, binding)) = adoption {
                    // Keep its adoption through the remaining issuer lifetime.
                    self.1.push(AdoptedBinding {
                        owner,
                        binding,
                        view: request.view_id,
                        viewer: id,
                        until: now + LIFETIME * 2,
                    });
                }
                self.0.push(Entry {
                    id,
                    owner_id,
                    owner,
                    target: request.target,
                    view_id: request.view_id,
                    binding: request.binding,
                    expires: now + LIFETIME,
                    viewing: Arc::new(Assignment::new(now + LIFETIME)),
                    helper: None,
                });
                Ok(Response::Watching {
                    viewer_id: id,
                    helper_connected: false,
                })
            }
        }
    }

    pub(super) fn select(
        &self,
        now: Instant,
        target: Target,
        expected: Option<Uuid>,
        mut belongs_to_scope: impl FnMut(&Owner) -> bool,
    ) -> Result<Uuid, Failure> {
        let mut choices = self.0.iter().filter(|entry| {
            entry.target == target
                && entry.expires > now
                && expected.is_none_or(|id| entry.id == id)
                && belongs_to_scope(&entry.owner)
        });
        let viewer = choices.next().ok_or(Failure::NotFound)?;
        if choices.next().is_some() {
            return Err(Failure::ViewerRequired);
        }
        Ok(viewer.id)
    }

    pub(super) fn helper(
        &self,
        now: Instant,
        viewer_id: Uuid,
    ) -> Option<CurrentHelper<'_, Owner, HelperOwner>> {
        let entry = self
            .0
            .iter()
            .find(|entry| entry.id == viewer_id && entry.expires > now)?;
        let binding = entry
            .helper
            .as_ref()
            .filter(|helper| helper.expires > now)?;
        Some(CurrentHelper {
            viewer: &entry.owner,
            owner: &binding.owner,
            active: ActiveHelper {
                lease: Lease {
                    helper_id: binding.id,
                    viewer_id,
                },
                assignment: binding.assignment.clone(),
            },
        })
    }

    pub(super) fn owner(
        &self,
        id: Uuid,
        now: Instant,
    ) -> Option<(Target, &Owner, &Arc<Assignment>)> {
        self.0
            .iter()
            .find(|entry| entry.id == id && entry.expires > now)
            .map(|entry| (entry.target, &entry.owner, &entry.viewing))
    }

    pub(super) fn is_bound(&self, viewer: Uuid, now: Instant) -> bool {
        self.0
            .iter()
            .any(|entry| entry.id == viewer && entry.expires > now && entry.binding.is_some())
    }

    pub(super) fn managed_owner(
        &self,
        select: &sodashitsu_protocol::web_preview::managed::Select,
        now: Instant,
    ) -> Option<(Target, &Owner, &Arc<Assignment>)> {
        self.0
            .iter()
            .find(|entry| {
                entry.id == select.viewer_id
                    && entry.view_id == select.view_id
                    && entry.expires > now
                    && entry.binding.is_some_and(|binding| {
                        bool::from(binding.bytes().ct_eq(select.binding.bytes()))
                    })
            })
            .map(|entry| (entry.target, &entry.owner, &entry.viewing))
    }

    pub(super) fn adopted_before(
        &self,
        select: &sodashitsu_protocol::web_preview::managed::Select,
        realm: &WeakActor,
        connection: &ConnectionGrant,
        origin: &PreviewOrigin,
        now: Instant,
    ) -> bool {
        self.1.iter().any(|entry| {
            entry.until > now
                && entry.view == select.view_id
                && entry.viewer == select.viewer_id
                && entry.owner.origin == *origin
                && entry.owner.realm.same_realm(realm)
                && entry.owner.connection.id() != connection.id()
                && entry.owner.connection.same_session(connection)
                && bool::from(entry.binding.bytes().ct_eq(select.binding.bytes()))
        })
    }

    pub(super) fn update_helper(
        &mut self,
        now: Instant,
        owner_id: Uuid,
        owner: HelperOwner,
        request: HelperRequest,
    ) -> Result<ActiveHelper, Failure> {
        let (viewer_id, expected) = match request {
            HelperRequest::Attach { viewer_id } => (viewer_id, None),
            HelperRequest::Renew(lease) => (lease.viewer_id, Some(lease.helper_id)),
        };
        let index = self
            .0
            .iter()
            .position(|entry| entry.id == viewer_id && entry.expires > now)
            .ok_or(Failure::NotFound)?;
        let active = self.0[index]
            .helper
            .as_ref()
            .filter(|helper| helper.expires > now);
        match (expected, active) {
            (Some(id), Some(helper)) if helper.id == id && helper.owner_id == owner_id => {}
            (Some(_), _) => return Err(Failure::NotFound),
            (None, Some(helper)) if helper.owner_id != owner_id => return Err(Failure::Busy),
            (None, _) => {}
        }
        let expires = now + HELPER_LIFETIME;
        let assignment_deadline = expires.min(self.0[index].expires);
        if active.is_some() {
            let helper = self.0[index].helper.as_mut().expect("current helper");
            helper.expires = expires;
            helper.assignment.update_deadline(assignment_deadline);
        } else {
            let id = new_id()?;
            for entry in &mut self.0 {
                if entry
                    .helper
                    .as_ref()
                    .is_some_and(|helper| helper.owner_id == owner_id)
                {
                    entry.helper = None;
                }
            }
            self.0[index].helper = Some(Helper {
                id,
                owner_id,
                owner,
                expires,
                assignment: Arc::new(Assignment::new(assignment_deadline)),
            });
        }
        let entry = &self.0[index];
        let helper = entry.helper.as_ref().expect("assigned helper");
        Ok(ActiveHelper {
            lease: Lease {
                helper_id: helper.id,
                viewer_id,
            },
            assignment: helper.assignment.clone(),
        })
    }

    pub(super) fn retain_helpers(
        &mut self,
        now: Instant,
        mut current: impl FnMut(&HelperOwner) -> bool,
    ) {
        for entry in &mut self.0 {
            if entry
                .helper
                .as_ref()
                .is_some_and(|helper| helper.expires <= now || !current(&helper.owner))
            {
                entry.helper = None;
            }
        }
    }

    pub(super) fn retain_current(
        &mut self,
        now: Instant,
        mut current: impl FnMut(Target, &Owner) -> bool,
    ) {
        self.0
            .retain(|entry| entry.expires > now && current(entry.target, &entry.owner));
    }

    pub(super) fn list(&self, now: Instant, target: Target) -> Vec<Viewer> {
        self.0
            .iter()
            .filter(|entry| entry.target == target && entry.expires > now)
            .map(|entry| Viewer { id: entry.id })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::{
        pane_invocation::Target as PaneTarget,
        web_preview::{PANE_REPLY_BYTES, Reply, encode_pane_reply, parse_pane_reply},
    };

    fn id(number: u128) -> Uuid {
        Uuid::from_u128(number)
    }

    fn target(pane: u128) -> Target {
        Target {
            workspace_id: id(1),
            pane_id: id(pane),
            run_id: id(pane + 20),
        }
    }

    fn watch(target: Target, view: u128) -> Request {
        Request {
            method: Method::Watch,
            target,
            view_id: id(view),
            expected_viewer: None,
            binding: None,
        }
    }

    fn watching(result: Result<Response, Failure>) -> Uuid {
        let Response::Watching { viewer_id, .. } = result.unwrap() else {
            panic!("expected a viewer registration");
        };
        viewer_id
    }

    #[test]
    fn preview_helpers_expire_and_move_without_reviving_an_old_lease() {
        let now = Instant::now();
        let mut viewers: Viewers<_, u128> = Viewers::default();
        let here = watching(viewers.apply(now, id(1), (), watch(target(2), 2)));
        let there = watching(viewers.apply(now, id(3), (), watch(target(4), 4)));
        let attach = |id| HelperRequest::Attach { viewer_id: id };
        let first = viewers.update_helper(now, id(5), 5, attach(here)).unwrap();
        let survivor = viewers.update_helper(now, id(6), 6, attach(there)).unwrap();
        assert!(matches!(
            viewers.update_helper(now, id(7), 7, attach(here)),
            Err(Failure::Busy)
        ));
        assert!(matches!(
            viewers.update_helper(now, id(7), 7, HelperRequest::Renew(first.lease)),
            Err(Failure::NotFound)
        ));
        let almost = now + HELPER_LIFETIME - Duration::from_millis(1);
        let extended = viewers
            .update_helper(almost, id(5), 5, HelperRequest::Renew(first.lease))
            .unwrap();
        assert_eq!(extended.lease, first.lease);
        let boundary = almost + HELPER_LIFETIME;
        assert!(matches!(
            viewers.update_helper(boundary, id(5), 5, HelperRequest::Renew(first.lease)),
            Err(Failure::NotFound)
        ));
        // Cleanup also retires grants retained for a queued publication.
        viewers.retain_helpers(boundary, |_| true);
        assert!(first.assignment.live.while_open(|| ()).is_none());
        assert!(survivor.assignment.live.while_open(|| ()).is_none());
        let next = viewers
            .update_helper(boundary, id(7), 7, attach(here))
            .unwrap();
        let moved = viewers
            .update_helper(boundary, id(7), 7, attach(there))
            .unwrap();
        assert_ne!(next.lease.helper_id, moved.lease.helper_id);
        assert!(next.assignment.live.while_open(|| ()).is_none());
        assert!(moved.assignment.live.while_open(|| ()).is_some());
        viewers.retain_current(boundary, |pane, _| pane == target(2));
        assert!(moved.assignment.live.while_open(|| ()).is_none());
        assert!(matches!(
            viewers.update_helper(boundary, id(7), 7, attach(there)),
            Err(Failure::NotFound)
        ));
    }

    #[test]
    fn preview_viewer_refresh_updates_the_existing_helper_deadline() {
        let now = Instant::now();
        let mut viewers: Viewers<_, ()> = Viewers::default();
        let original = watch(target(2), 3);
        let viewer_id = watching(viewers.apply(now, id(1), (), original));
        let later = now + LIFETIME - Duration::from_secs(1);
        let initial = viewers
            .update_helper(later, id(5), (), HelperRequest::Attach { viewer_id })
            .unwrap();
        assert_eq!(initial.assignment.expires(), now + LIFETIME);
        let mut refresh = original;
        refresh.expected_viewer = Some(viewer_id);
        assert_eq!(
            watching(viewers.apply(later, id(1), (), refresh)),
            viewer_id
        );
        let current = viewers.helper(later, viewer_id).unwrap();
        assert_eq!(current.active.lease, initial.lease);
        assert!(Arc::ptr_eq(&current.active.assignment, &initial.assignment));
        assert_eq!(initial.assignment.expires(), later + HELPER_LIFETIME);
    }

    #[test]
    fn preview_helper_capacity_is_bounded_by_the_viewer_capacity() {
        let now = Instant::now();
        let mut viewers: Viewers<_, ()> = Viewers::default();
        let target = target(2);
        for value in 1..=MAX_VIEWERS as u128 {
            let viewer_id = watching(viewers.apply(now, id(99), (), watch(target, value)));
            let ready = viewers
                .update_helper(
                    now,
                    id(value + 100),
                    (),
                    HelperRequest::Attach { viewer_id },
                )
                .unwrap();
            assert_eq!(ready.lease.viewer_id, viewer_id);
        }
        assert_eq!(
            viewers.apply(now, id(99), (), watch(target, MAX_VIEWERS as u128 + 1)),
            Err(Failure::Capacity)
        );
        assert!(matches!(
            viewers.update_helper(
                now,
                id(500),
                (),
                HelperRequest::Attach { viewer_id: id(501) }
            ),
            Err(Failure::NotFound)
        ));
        viewers.retain_helpers(now, |_| false);
        assert_eq!(viewers.list(now, target).len(), MAX_VIEWERS);
    }

    #[test]
    fn preview_viewers_share_view_ids_only_within_the_same_live_owner() {
        let now = Instant::now();
        let mut viewers: Viewers<_, ()> = Viewers::default();
        let current = watch(target(2), 7);
        let first = watching(viewers.apply(now, id(3), (), current));
        let second = watching(viewers.apply(now, id(4), (), current));
        assert_ne!(first, second);
        assert_eq!(
            viewers.list(now, current.target),
            vec![Viewer { id: first }, Viewer { id: second }]
        );
        assert!(viewers.list(now, target(6)).is_empty());

        let later = now + Duration::from_secs(1);
        let replace_target = Request {
            target: target(6),
            ..current
        };
        assert_eq!(
            viewers.apply(later, id(3), (), replace_target),
            Err(Failure::Changed)
        );
        assert_eq!(viewers.0[0].expires, now + LIFETIME);
        for method in [Method::Watch, Method::Unwatch] {
            let foreign = Request {
                method,
                expected_viewer: Some(first),
                ..current
            };
            assert_eq!(
                viewers.apply(later, id(4), (), foreign),
                Err(Failure::NotFound)
            );
        }
        assert_eq!(
            viewers.list(later, current.target),
            vec![Viewer { id: first }, Viewer { id: second }]
        );

        let remove = Request {
            method: Method::Unwatch,
            expected_viewer: Some(first),
            ..current
        };
        assert_eq!(
            viewers.apply(later, id(3), (), remove),
            Ok(Response::Unwatched(true))
        );
        assert_eq!(
            viewers.apply(later, id(3), (), remove),
            Err(Failure::NotFound)
        );
        assert_ne!(
            watching(viewers.apply(later, id(3), (), replace_target)),
            first
        );
        let remove = Request {
            method: Method::Unwatch,
            ..replace_target
        };
        assert_eq!(
            viewers.apply(later, id(3), (), remove),
            Ok(Response::Unwatched(true))
        );
        assert_eq!(
            viewers.apply(later, id(3), (), remove),
            Ok(Response::Unwatched(false))
        );
    }

    #[test]
    fn preview_viewers_capacity_renewal_and_expiry_preserve_the_bounded_reply() {
        let now = Instant::now();
        let mut viewers: Viewers<_, ()> = Viewers::default();
        let target = target(2);
        let owner = id(3);
        let ids: Vec<_> = (1..=MAX_VIEWERS)
            .map(|index| watching(viewers.apply(now, owner, index, watch(target, index as u128))))
            .collect();
        let excess = watch(target, MAX_VIEWERS as u128 + 1);
        assert_eq!(viewers.apply(now, owner, 0, excess), Err(Failure::Capacity));
        let listed = viewers.list(now, target);
        assert_eq!(listed.len(), MAX_VIEWERS);
        let target_wire = PaneTarget {
            pane_id: target.pane_id,
            run_id: target.run_id,
        };
        let response = encode_pane_reply(target_wire, Ok(Reply::Viewers(listed.clone()))).unwrap();
        assert!(response.len() <= PANE_REPLY_BYTES);
        assert_eq!(
            parse_pane_reply(&response, target_wire),
            Some(Ok(serde_json::json!({"viewers":listed})))
        );

        let last_second = now + LIFETIME - Duration::from_secs(1);
        let renew = Request {
            expected_viewer: Some(ids[0]),
            ..watch(target, 1)
        };
        assert_eq!(viewers.list(last_second, target).len(), MAX_VIEWERS);
        assert_eq!(
            watching(viewers.apply(last_second, owner, 1, renew)),
            ids[0]
        );
        let expiry = now + LIFETIME;
        let stale = Request {
            expected_viewer: Some(ids[1]),
            ..watch(target, 2)
        };
        assert_eq!(
            viewers.apply(expiry, owner, 2, stale),
            Err(Failure::NotFound)
        );
        assert_eq!(viewers.list(expiry, target), vec![Viewer { id: ids[0] }]);
        viewers.retain_current(expiry, |run, _| run == target);
        assert_eq!(viewers.list(expiry, target), vec![Viewer { id: ids[0] }]);
        let extra = watching(viewers.apply(expiry, owner, 0, excess));
        assert_ne!(extra, ids[0]);
        viewers.retain_current(expiry, |_, authority| *authority != 0);
        assert_eq!(viewers.list(expiry, target), vec![Viewer { id: ids[0] }]);
    }
}

#[cfg(test)]
#[test]
fn an_expired_viewing_permission_cannot_extend_its_lifetime() {
    let now = Instant::now();
    let first_deadline = now + LIFETIME;
    let viewing = Assignment::new(first_deadline);
    let next_deadline = first_deadline + LIFETIME;
    assert!(!viewing.renew_viewing(first_deadline, next_deadline));
    assert_eq!(viewing.expires(), first_deadline);
    assert!(viewing.renew_viewing(first_deadline - Duration::from_nanos(1), next_deadline));
    assert_eq!(viewing.expires(), next_deadline);
    viewing.live.close();
    assert!(!viewing.renew_viewing(first_deadline, next_deadline + LIFETIME));
}
