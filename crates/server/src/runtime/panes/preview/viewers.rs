//! Short-lived permissions owned by the browser connection and pane run.
use super::new_id;
use sodashitsu_protocol::web_preview::{
    Failure, Target,
    viewers::{MAX_VIEWERS, Method, Request, Response, Viewer},
};
use std::time::{Duration, Instant};
use uuid::Uuid;

const LIFETIME: Duration = Duration::from_secs(90);

struct Entry<Owner> {
    id: Uuid,
    owner_id: Uuid,
    owner: Owner,
    target: Target,
    view_id: Uuid,
    expires: Instant,
}

pub(super) struct Viewers<Owner>(Vec<Entry<Owner>>);

impl<Owner> Default for Viewers<Owner> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<Owner> Viewers<Owner> {
    pub(super) fn apply(
        &mut self,
        now: Instant,
        owner_id: Uuid,
        owner: Owner,
        request: Request,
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
        match (request.method, index) {
            (Method::Unwatch, index) => {
                if let Some(index) = index {
                    self.0.remove(index);
                }
                Ok(Response::Unwatched(index.is_some()))
            }
            (Method::Watch, Some(index)) => {
                let entry = &mut self.0[index];
                entry.expires = now + LIFETIME;
                Ok(Response::Watching(entry.id))
            }
            (Method::Watch, None) => {
                self.0.retain(|entry| entry.expires > now);
                if self.0.len() >= MAX_VIEWERS {
                    return Err(Failure::Capacity);
                }
                let id = new_id()?;
                self.0.push(Entry {
                    id,
                    owner_id,
                    owner,
                    target: request.target,
                    view_id: request.view_id,
                    expires: now + LIFETIME,
                });
                Ok(Response::Watching(id))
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
        }
    }

    fn watching(result: Result<Response, Failure>) -> Uuid {
        let Response::Watching(id) = result.unwrap() else {
            panic!("expected a viewer registration");
        };
        id
    }

    #[test]
    fn preview_viewers_share_view_ids_only_within_the_same_live_owner() {
        let now = Instant::now();
        let mut viewers = Viewers::default();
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
        let mut viewers = Viewers::default();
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
