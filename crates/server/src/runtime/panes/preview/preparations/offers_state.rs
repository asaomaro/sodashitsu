//! The handoff and acknowledgement share the original preparation slot.
use super::{
    Acceptance, BoundOwners, Entry, Failure, Instant, OfferJob, Registry, Requester, ResultReply,
    ViewerOwner, admission, agents, closed_owner, offers, request_time,
};
use offers::{Endpoint, Reply, Request, Status, Summary, ViewRequest};
use std::time::Duration;
use uuid::Uuid;

pub(super) enum Stage {
    Queued,
    Taken,
    Offered(Offer),
}

pub(super) struct Offer {
    pub(super) endpoint: Endpoint,
    pub(super) expires: Instant,
    navigation: Option<Navigation>,
}

struct Navigation {
    id: Uuid,
    read: bool,
}

impl Stage {
    pub(super) fn offer(&self) -> Option<&Offer> {
        match self {
            Self::Offered(offer) => Some(offer),
            _ => None,
        }
    }
}

impl<Owner> Entry<Owner> {
    pub(super) fn deadline(&self) -> Instant {
        match self.state.offer() {
            Some(offer) if self.accepted() => offer.expires,
            Some(offer) => offer.expires.min(self.expires),
            None => self.expires,
        }
    }
}

impl Registry {
    pub(in crate::runtime::panes::preview) fn offer(
        &mut self,
        job: &OfferJob,
        viewer: Option<&ViewerOwner>,
    ) -> ResultReply<Reply> {
        if let Request::List { viewer_id } = job.request {
            return self.offer_list(job, viewer_id, viewer);
        }
        let request_id = match job.request {
            Request::Ready { request_id, .. }
            | Request::Status { request_id }
            | Request::HelperReadiness { request_id, .. } => request_id,
            Request::Get(view)
            | Request::Accept(view)
            | Request::Close(view)
            | Request::ViewReadiness { view, .. } => view.request_id,
            Request::List { .. } => unreachable!("list is handled separately"),
        };
        let Some(index) = self
            .0
            .entries
            .iter()
            .position(|entry| entry.id == request_id)
        else {
            return Ok(Err(Failure::NotFound));
        };
        let entry = &mut self.0.entries[index];
        if !entry.has_caller(job) {
            return Ok(Err(Failure::NotFound));
        }
        let include_requester = matches!(job.request, Request::Status { .. }) || !entry.accepted();
        let owners = entry.owner.connections.clone();
        let require_read = matches!(&owners.requester, Requester::Pane(_));
        let helper = entry.owner.helper.clone();
        let live = entry.live.clone();
        #[cfg(test)]
        if matches!(job.request, Request::Close(_))
            && let Some((reached, resume)) = entry.pause_view_close.lock().unwrap().take()
        {
            reached.send(()).unwrap();
            resume
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap();
        }
        let decision = owners.publish(include_requester, || {
            let _admission = admission(job)?;
            let _helper = helper.live.lock_open().ok_or(agents::Failure::Changed)?;
            let decision = {
                let _entry = live.lock_open().ok_or(agents::Failure::Changed)?;
                let now = request_time(job)?;
                if now >= helper.expires() {
                    return Ok(Err(Failure::NotFound));
                }
                entry.offer_operation(&job.request, now, require_read)
            };
            if matches!(decision, Ok(Ok(OfferEffect::Close))) {
                #[cfg(test)]
                assert!(job.admission.locked_for_test());
                entry.view_closed.store(true, super::Ordering::Release);
                live.close();
            }
            decision
        });
        match decision {
            Ok(Ok(OfferEffect::Close)) => {
                self.0.entries.remove(index);
                Ok(Ok((Reply::Closed, None)))
            }
            Ok(Ok(OfferEffect::Reply(reply))) => {
                let include_requester =
                    matches!(job.request, Request::Status { .. }) || !entry.accepted();
                Ok(Ok((reply, Some(entry.proof(include_requester)))))
            }
            Ok(Err(failure)) => Ok(Err(failure)),
            Err(agents::Failure::Changed)
                if matches!(job.request, Request::Close(_))
                    && include_requester
                    && matches!(&owners.requester, Requester::Pane(live) if live.while_open(|| ()).is_none())
                    && owners.current_with_helper(&helper) =>
            {
                Ok(Err(Failure::NotFound))
            }
            Err(error) => closed_owner(Err(error)),
        }
    }

    fn offer_list(
        &self,
        job: &OfferJob,
        viewer_id: uuid::Uuid,
        viewer: Option<&ViewerOwner>,
    ) -> ResultReply<Reply> {
        let Some(viewer) =
            viewer.filter(|viewer| viewer.connection.grant.id() == job.connection.id())
        else {
            return Ok(Err(Failure::NotFound));
        };
        let offers = self
            .0
            .entries
            .iter()
            .filter(|entry| entry.lease.viewer_id == viewer_id)
            .filter_map(Entry::offer_summary)
            .collect();
        closed_owner(
            viewer
                .scope
                .publish_preview_owners([&viewer.connection], || {
                    let _admission = admission(job)?;
                    request_time(job)?;
                    Ok(Ok((Reply::List(offers), None)))
                }),
        )
    }
}

enum OfferEffect {
    Reply(Reply),
    Close,
}

impl Entry<BoundOwners> {
    fn offer_summary(&self) -> Option<Summary> {
        self.state.offer()?;
        self.proof(!self.accepted())
            .publish(|| {
                let status = if self.accepted() {
                    Status::ViewOpened
                } else {
                    Status::Ready
                };
                Ok(Summary {
                    request_id: self.id,
                    app: self.app.clone(),
                    status,
                })
            })
            .ok()
    }

    fn has_caller(&self, job: &OfferJob) -> bool {
        let caller = job.connection.id();
        match job.request {
            Request::Ready { lease, .. } | Request::HelperReadiness { lease, .. } => {
                self.lease == lease && self.owner.connections.helper.grant.id() == caller
            }
            Request::Status { .. } => self.owner_id == Some(caller),
            Request::Get(view)
            | Request::Accept(view)
            | Request::Close(view)
            | Request::ViewReadiness { view, .. } => self.is_viewer(view, caller),
            Request::List { .. } => false,
        }
    }

    fn is_viewer(&self, view: ViewRequest, caller: uuid::Uuid) -> bool {
        self.lease.viewer_id == view.viewer_id
            && self.owner.connections.viewer.connection.grant.id() == caller
    }
}

impl<Owner> Entry<Owner> {
    fn offer_operation(
        &mut self,
        request: &Request,
        now: Instant,
        require_read: bool,
    ) -> agents::Result<Result<OfferEffect, Failure>> {
        if now >= self.deadline() {
            return Ok(Err(Failure::NotFound));
        }
        let outcome = match request {
            Request::Ready { endpoint, .. } if matches!(self.state, Stage::Taken) => {
                let Some(expires) =
                    proposal_deadline(endpoint.expires_at_ms(), agents::now()?, now)
                else {
                    return Ok(Err(Failure::Invalid));
                };
                self.state = Stage::Offered(Offer {
                    endpoint: endpoint.clone(),
                    expires,
                    navigation: None,
                });
                OfferEffect::Reply(Reply::Ready)
            }
            Request::Get(_) => {
                let Some(offer) = self.state.offer() else {
                    return Ok(Err(Failure::NotFound));
                };
                OfferEffect::Reply(Reply::Offer {
                    request_id: self.id,
                    endpoint: offer.endpoint.clone(),
                })
            }
            Request::ViewReadiness { navigation_id, .. } => {
                let Stage::Offered(offer) = &mut self.state else {
                    return Ok(Err(Failure::NotFound));
                };
                if offer.navigation.is_none() && self.accepted.borrow().is_none() {
                    offer.navigation = Some(Navigation {
                        id: *navigation_id,
                        read: false,
                    });
                }
                let Some(navigation) = offer
                    .navigation
                    .as_ref()
                    .filter(|navigation| navigation.id == *navigation_id)
                else {
                    return Ok(Err(Failure::NotFound));
                };
                OfferEffect::Reply(Reply::Readiness(navigation.read))
            }
            Request::HelperReadiness { navigation_id, .. } => {
                let Stage::Offered(offer) = &mut self.state else {
                    return Ok(Err(Failure::NotFound));
                };
                let Some(navigation) = offer
                    .navigation
                    .as_mut()
                    .filter(|navigation| navigation.id == *navigation_id)
                else {
                    return Ok(Err(Failure::NotFound));
                };
                navigation.read = true;
                OfferEffect::Reply(Reply::ReadRecorded)
            }
            Request::Accept(_) => {
                let Stage::Offered(offer) = &mut self.state else {
                    return Ok(Err(Failure::NotFound));
                };
                if offer
                    .navigation
                    .as_ref()
                    .map_or(require_read, |navigation| !navigation.read)
                {
                    return Ok(Err(Failure::NotFound));
                }
                #[cfg(test)]
                if let Some((reached, resume)) = self.pause_acceptance.lock().unwrap().take() {
                    reached.send(()).unwrap();
                    resume.recv_timeout(Duration::from_secs(3)).unwrap();
                }
                self.accepted.send_if_modified(|accepted| {
                    if accepted.is_some() {
                        return false;
                    }
                    *accepted = Some(Acceptance {
                        at: now,
                        expires: offer.expires,
                    });
                    true
                });
                OfferEffect::Reply(Reply::Accepted(self.id))
            }
            Request::Status { .. } => OfferEffect::Reply(Reply::Status {
                request_id: self.id,
                accepted: self.accepted(),
            }),
            Request::Close(_) if self.state.offer().is_some() => OfferEffect::Close,
            _ => return Ok(Err(Failure::NotFound)),
        };
        Ok(Ok(outcome))
    }
}

fn proposal_deadline(expires_ms: u64, now_ms: u64, now: Instant) -> Option<Instant> {
    let delta = expires_ms.checked_sub(now_ms)?;
    if !(1..=offers::MAX_LIFETIME_MS).contains(&delta) {
        return None;
    }
    now.checked_add(Duration::from_millis(delta))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::panes::preview::preparations::{LIFETIME, MAX_REQUESTS, Requests};
    use sodashitsu_protocol::web_preview::{App, Name, State, Target, helper::Lease};
    use std::num::NonZeroU16;
    use uuid::Uuid;

    fn app() -> App {
        App {
            id: Uuid::from_u128(1),
            generation: Uuid::from_u128(2),
            target: Target {
                workspace_id: Uuid::from_u128(3),
                pane_id: Uuid::from_u128(4),
                run_id: Uuid::from_u128(5),
            },
            name: Name::parse("fixture").unwrap(),
            port: NonZeroU16::new(5173).unwrap(),
            state: State::Registered,
        }
    }

    fn endpoint() -> Endpoint {
        let origin = "http://p0123456789abcdef0123456789abcdef.localhost:5173";
        Endpoint::new(
            origin.into(),
            format!("{origin}/.soda-preview/bootstrap#{}", "b".repeat(43)),
            1,
        )
        .unwrap()
    }

    fn accepted(result: agents::Result<Result<OfferEffect, Failure>>) -> bool {
        matches!(result, Ok(Ok(OfferEffect::Reply(Reply::Accepted(_)))))
    }

    #[test]
    fn preview_offers_cut_off_both_clocks_and_keep_accepted_slots_until_retirement() {
        let began = Instant::now();
        let early = began + Duration::from_secs(5);
        let later = began + Duration::from_secs(35);
        let last_prep = began + LIFETIME - Duration::from_millis(1);
        let lease = Lease {
            viewer_id: Uuid::from_u128(6),
            helper_id: Uuid::from_u128(7),
        };
        let requester = Uuid::from_u128(8);
        let mut requests = Requests::default();
        for index in 0..MAX_REQUESTS {
            let id = requests
                .reserve(began, app(), lease, Some(requester), ())
                .unwrap()
                .id;
            let entry = requests.entries.last_mut().unwrap();
            let deadline = if index == 0 { early } else { later };
            entry.state = Stage::Offered(Offer {
                endpoint: endpoint(),
                expires: deadline,
                navigation: None,
            });
            let view = ViewRequest {
                viewer_id: lease.viewer_id,
                request_id: id,
            };
            let boundary = entry.deadline();
            assert!(matches!(
                entry.offer_operation(&Request::Get(view), boundary, false),
                Ok(Err(Failure::NotFound))
            ));
            assert!(matches!(
                entry.offer_operation(&Request::Accept(view), boundary, false),
                Ok(Err(Failure::NotFound))
            ));
            assert!(accepted(entry.offer_operation(
                &Request::Accept(view),
                boundary - Duration::from_millis(1),
                false,
            )));
            assert_eq!(entry.deadline(), deadline);
            assert!(accepted(entry.offer_operation(
                &Request::Accept(view),
                deadline - Duration::from_millis(1),
                false,
            )));
            assert_eq!(entry.deadline(), deadline);
        }
        assert!(matches!(
            requests.reserve(
                early - Duration::from_millis(1),
                app(),
                lease,
                Some(requester),
                ()
            ),
            Err(Failure::Capacity)
        ));
        let id = requests.entries[1].id;
        assert!(!requests.cancel(last_prep, id, requester));
        let reclaimed = requests
            .reserve(last_prep, app(), lease, Some(requester), ())
            .unwrap()
            .id;
        assert_eq!(requests.entries.len(), MAX_REQUESTS);
        assert!(requests.cancel(last_prep, reclaimed, requester));
        requests.retain(began + LIFETIME, |_| true);
        assert_eq!(requests.entries.len(), MAX_REQUESTS - 1);
        requests.retain(later, |_| true);
        assert!(requests.entries.is_empty());
    }

    #[test]
    fn preview_offer_wall_clock_bounds_are_checked_before_mapping_to_monotonic_time() {
        let now = Instant::now();
        let wall = 100_000;
        assert_eq!(proposal_deadline(wall - 1, wall, now), None);
        assert_eq!(proposal_deadline(wall, wall, now), None);
        assert_eq!(
            proposal_deadline(wall + 1, wall, now),
            Some(now + Duration::from_millis(1))
        );
        assert_eq!(
            proposal_deadline(wall + offers::MAX_LIFETIME_MS, wall, now),
            Some(now + Duration::from_millis(offers::MAX_LIFETIME_MS))
        );
        assert_eq!(
            proposal_deadline(wall + offers::MAX_LIFETIME_MS + 1, wall, now),
            None
        );
    }
}
