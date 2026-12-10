//! B-side machine graph lane. Independent of normal terminal and graph RPC.
use super::{
    super::{Error, Result, Shared},
    mux::{PhysicalWrite, SendFence},
    realm::Actor,
    stream::MuxStream,
};
use sodashitsu_machines::control::Role;
use sodashitsu_protocol::graph_agent::{
    self, Evidence, Failure, Pane, Request, Response, Run, Sample,
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

mod approval_recipient;
mod approval_retire;
mod approval_source;
enum ReplyProof {
    Recipient(
        crate::runtime::panes::graph_remote_input::DeliveredRecipientProof,
        crate::runtime::panes::PinnedActor,
        Arc<crate::runtime::lifecycle::RunSendGate>,
        Option<Arc<sodashitsu_pty::InputGate>>,
    ),
    Catalog(
        crate::runtime::panes::Source,
        Arc<sodashitsu_domain::SessionDocument>,
        u64,
    ),
    Sample(
        crate::runtime::agents::Target,
        sodashitsu_agent_observation::GraphState,
    ),
    Tail(
        Arc<crate::runtime::panes::RemoteSourceAuthority>,
        crate::runtime::panes::PinnedActor,
        Option<sodashitsu_pty::OutputStamp>,
    ),
}
fn authorize<T>(
    grant: &crate::runtime::lifecycle::ConnectionGrant,
    actor: &super::realm::WeakActor,
    slot: &Mutex<Option<ReplyProof>>,
    publish: impl FnOnce() -> T,
) -> Option<T> {
    let slot = slot.lock().ok()?;
    match slot.as_ref() {
        None => grant.publish_with_attachment(Some(actor), publish).ok(),
        Some(ReplyProof::Catalog(source, document, revision)) => source
            .with_version(document, *revision, || {
                grant.publish_with_attachment(Some(actor), publish).ok()
            })
            .ok()
            .flatten(),
        Some(ReplyProof::Tail(scope, pinned, output)) => scope
            .with_current(|| {
                if !pinned.current() || Instant::now() >= pinned.expires {
                    return None;
                }
                match output {
                    Some(output) => output.with_current(publish),
                    None => Some(publish()),
                }
            })
            .flatten(),
        Some(ReplyProof::Recipient(proof, pin, gate, input)) => proof
            .binding
            .publish_run(&proof.grant, Some(&proof.actor), || {
                let _gate = gate
                    .lock_open()
                    .ok_or(crate::runtime::agents::Failure::Changed)?;
                let lane = proof
                    .lane
                    .lock()
                    .map_err(|_| crate::runtime::agents::Failure::Changed)?;
                if !*lane
                    || Instant::now() >= pin.expires
                    || !pin.current()
                    || !pin.image.same_image(&proof.image)
                {
                    return Ok(None);
                }
                let Some(_observed) =
                    proof
                        .selection
                        .lock_observed(proof.run.agent_id, None, Instant::now())
                else {
                    return Ok(None);
                };
                Ok(match input {
                    Some(input) => input.while_current(publish),
                    None => Some(publish()),
                })
            })
            .ok()
            .flatten(),
        Some(ReplyProof::Sample(target, state)) => {
            let selection = target.graph_selection()?;
            target
                .with_current(|| {
                    grant
                        .publish_with_attachment(Some(actor), || {
                            selection.with_observation(*state, publish)
                        })
                        .map_err(crate::runtime::agents::runtime)
                })
                .ok()
                .flatten()
        }
    }
}

struct DeliveryLane(Arc<Mutex<bool>>);
impl Drop for DeliveryLane {
    fn drop(&mut self) {
        if let Ok(mut alive) = self.0.lock() {
            *alive = false;
        }
    }
}

async fn read(stream: &mut MuxStream) -> Result<Request> {
    let n = stream.read_u32().await.map_err(|_| Error::Closed)? as usize;
    if n == 0 || n > graph_agent::FRAME_BYTES {
        return Err(Error::InvalidInput);
    }
    let mut bytes = vec![0; n];
    stream
        .read_exact(&mut bytes)
        .await
        .map_err(|_| Error::Closed)?;
    Request::parse(&bytes).map_err(|_| Error::InvalidInput)
}
async fn send(stream: &mut MuxStream, value: Response) -> Result<()> {
    let bytes = serde_json::to_vec(&value).map_err(|_| Error::Internal)?;
    if bytes.len() > graph_agent::FRAME_BYTES || Response::parse(&bytes).is_err() {
        return Err(Error::ObservationLimit);
    }
    tokio::time::timeout(Duration::from_secs(5), async {
        stream
            .write_all(&(bytes.len() as u32).to_be_bytes())
            .await
            .map_err(|_| Error::Closed)?;
        stream.write_all(&bytes).await.map_err(|_| Error::Closed)?;
        stream.flush().await.map_err(|_| Error::Closed)
    })
    .await
    .map_err(|_| Error::Unavailable)?
}

fn catalog(
    document: &sodashitsu_domain::SessionDocument,
    request_id: u64,
    sequence: u64,
) -> Result<Response> {
    let mut panes = Vec::new();
    let mut truncated = false;
    let mut used = 128usize;
    for workspace in &document.snapshot().workspaces {
        for tab in &workspace.tabs {
            for pane in &tab.panes {
                if pane.content.terminal().is_none() {
                    continue;
                }
                if panes.len() == graph_agent::MAX_PANES {
                    truncated = true;
                    break;
                }
                fn bounded(label: &str) -> String {
                    let mut end = label.len().min(512);
                    while !label.is_char_boundary(end) {
                        end -= 1;
                    }
                    label[..end].to_owned()
                }
                let row = Pane {
                    workspace_id: workspace.id,
                    tab_id: tab.id,
                    pane_id: pane.id,
                    workspace_label: bounded(&workspace.label),
                    tab_label: bounded(&tab.label),
                    label: bounded(pane.label.as_deref().unwrap_or("")),
                };
                let size = serde_json::to_vec(&row).map_err(|_| Error::Internal)?.len() + 1;
                if used + size > graph_agent::FRAME_BYTES {
                    truncated = true;
                    break;
                }
                used += size;
                panes.push(row);
            }
        }
    }
    Ok(Response::Catalog {
        request_id,
        sequence,
        panes,
        truncated,
    })
}

pub(super) async fn run(mut stream: MuxStream, shared: Arc<Shared>, actor: Actor) -> Result<()> {
    if actor.role() != Role::GraphAgent {
        return Err(Error::Unauthorized);
    }
    let lease = Arc::new(
        shared
            .clients
            .register(&shared.auth, actor.secret().ok_or(Error::Unauthorized)?)?,
    );
    let grant = lease.grant(&shared.auth)?;
    let weak = actor.downgrade();
    let slot = Arc::new(Mutex::new(None));
    let check_grant = grant.clone();
    let check_actor = weak.clone();
    let check_slot = slot.clone();
    let physical_grant = grant.clone();
    let physical_actor = weak.clone();
    let physical_slot = slot.clone();
    let fence = Arc::new(SendFence {
        #[cfg(test)]
        after_data_check: None,
        check: Box::new(move || {
            authorize(&check_grant, &check_actor, &check_slot, || ()).is_some()
        }),
        run_gate: None,
        physical_write: Some(PhysicalWrite {
            deadline: None,
            authorize: Box::new(move |poll| {
                authorize(&physical_grant, &physical_actor, &physical_slot, poll)
            }),
        }),
    });
    stream.install_send_fence(&fence)?;
    let first = tokio::time::timeout(Duration::from_secs(5), read(&mut stream))
        .await
        .map_err(|_| Error::Unavailable)??;
    match first {
        Request::Catalog { request_id } => {
            let source = shared.panes.source();
            let mut changed = source.changed();
            let (document, revision) = source.current_with_revision()?;
            let value = catalog(&document, request_id, 1)?;
            *slot.lock().map_err(|_| Error::Internal)? =
                Some(ReplyProof::Catalog(source, document, revision));
            send(&mut stream, value).await?;
            let closed = stream.peer_ended();
            tokio::pin!(closed);
            tokio::select! { biased;
                _ = changed.changed() => Err(Error::Conflict),
                _ = &mut closed => Err(Error::Closed),
            }
        }
        Request::WatchCatalog { request_id } => {
            let source = shared.panes.source();
            let mut changed = source.changed();
            let mut sequence = 0u64;
            let mut prior: Option<(Vec<Pane>, bool)> = None;
            loop {
                let (document, _revision) = source.current_with_revision()?;
                let next = sequence
                    .checked_add(1)
                    .filter(|n| *n <= 9_007_199_254_740_991)
                    .ok_or(Error::Closed)?;
                let Response::Catalog {
                    panes, truncated, ..
                } = catalog(&document, request_id, next)?
                else {
                    return Err(Error::Internal);
                };
                if prior
                    .as_ref()
                    .is_none_or(|old| old.0 != panes || old.1 != truncated)
                {
                    sequence = next;
                    // A read-only watched snapshot may finish even if an unrelated
                    // source publication races the physical write. The next ACK
                    // and changed notification coalesce and send the latest data.
                    *slot.lock().map_err(|_| Error::Internal)? = None;
                    send(
                        &mut stream,
                        Response::Catalog {
                            request_id,
                            sequence,
                            panes: panes.clone(),
                            truncated,
                        },
                    )
                    .await?;
                    let ack = tokio::time::timeout(Duration::from_secs(5), read(&mut stream))
                        .await
                        .map_err(|_| Error::Unavailable)??;
                    if !matches!(ack, Request::CatalogAck { request_id: id, sequence: n } if id == request_id && n == sequence)
                    {
                        return Err(Error::InvalidInput);
                    }
                    prior = Some((panes, truncated));
                }
                let closed = stream.peer_ended();
                tokio::pin!(closed);
                tokio::select! { biased;
                    result = changed.changed() => if result.is_err() { return Err(Error::Closed); },
                    _ = &mut closed => return Err(Error::Closed),
                }
            }
        }
        Request::Observe { request_id, panes } => {
            let lane = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
            let _guard = shared.panes.graph_remote_guard(lane);
            let mut events = shared.panes.graph_remote_events();
            let mut last = shared
                .panes
                .graph_remote_demand(lane, panes.clone(), grant.clone(), weak.clone())
                .await?;
            send(
                &mut stream,
                Response::Baseline {
                    request_id,
                    sequence: last,
                    panes,
                },
            )
            .await?;
            loop {
                let request = tokio::time::timeout(Duration::from_secs(30), read(&mut stream))
                    .await
                    .map_err(|_| Error::Unavailable)??;
                let Request::Sample {
                    request_id,
                    pane_id,
                } = request
                else {
                    return Err(Error::InvalidInput);
                };
                // The next request proves that all preceding response bytes arrived.
                *slot.lock().map_err(|_| Error::Internal)? = None;
                loop {
                    match events.try_recv() {
                        Ok((sequence, _pane, _identity)) if sequence <= last => continue,
                        Ok((sequence, pane, identity)) if last.checked_add(1) == Some(sequence) => {
                            last = sequence;
                            let (run_id, agent_id) = identity
                                .map_or((None, None), |(run, agent)| (Some(run), Some(agent)));
                            send(
                                &mut stream,
                                Response::Changed {
                                    sequence,
                                    pane_id: pane,
                                    run_id,
                                    agent_id,
                                },
                            )
                            .await?;
                        }
                        Ok(_)
                        | Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_))
                        | Err(tokio::sync::broadcast::error::TryRecvError::Closed) => {
                            return Err(Error::Conflict);
                        }
                        Err(tokio::sync::broadcast::error::TryRecvError::Empty) => break,
                    }
                }
                let sample = shared
                    .panes
                    .graph_remote_sample(lane, pane_id, grant.clone(), weak.clone())
                    .await?;
                let (sequence, sample) = match sample {
                    Some((sequence, target, observation, display)) => {
                        let document = shared.panes.source().changed().borrow().clone();
                        let location = document.snapshot().workspaces.iter().find_map(|w| {
                            w.tabs.iter().find_map(|t| {
                                t.panes
                                    .iter()
                                    .any(|p| p.id == pane_id && p.content.terminal().is_some())
                                    .then_some((w.id, t.id))
                            })
                        });
                        let sample = location.and_then(|(workspace_id, tab_id)| {
                            let elapsed = Instant::now()
                                .checked_duration_since(observation.state.captured_at)?;
                            let age_ms =
                                u64::try_from((elapsed.as_nanos() + 999_999) / 1_000_000).ok()?;
                            if age_ms >= graph_agent::MAX_AGE_MS {
                                return None;
                            }
                            let evidence = match observation.state.evidence {
                                sodashitsu_agent_observation::Evidence::ScreenIdle => {
                                    Evidence::Idle
                                }
                                sodashitsu_agent_observation::Evidence::ScreenWorking => {
                                    Evidence::Working
                                }
                                sodashitsu_agent_observation::Evidence::ScreenBlocked => {
                                    Evidence::Blocked
                                }
                                sodashitsu_agent_observation::Evidence::None => Evidence::Unknown,
                            };
                            Some(Sample {
                                run: Run {
                                    workspace_id,
                                    tab_id,
                                    pane_id,
                                    run_id: observation.state.run_id,
                                    agent_id: observation.state.agent_id,
                                },
                                evidence,
                                kind: observation.kind,
                                completed: observation.state.completed,
                                approval_round: observation.state.approval_round,
                                age_ms,
                                display: display.map(|state| graph_agent::Display {
                                    since_ms: state.since_ms,
                                    completion_seq: state.completion_seq,
                                    seen_seq: state.seen_seq,
                                }),
                            })
                        });
                        if sample.is_some() {
                            *slot.lock().map_err(|_| Error::Internal)? =
                                Some(ReplyProof::Sample(target, observation.state));
                        }
                        (sequence.max(1), sample)
                    }
                    None => (last, None),
                };
                send(
                    &mut stream,
                    Response::Sample {
                        request_id,
                        sequence,
                        sample,
                    },
                )
                .await?;
            }
        }
        Request::Deliver {
            request_id,
            run,
            text,
        } => {
            let lane = DeliveryLane(Arc::new(Mutex::new(true)));
            let worker_shared = shared.clone();
            let worker_lane = lane.0.clone();
            let worker_grant = grant.clone();
            let worker_actor = weak.clone();
            let worker_lease = lease.clone();
            let worker = tokio::spawn(async move {
                worker_shared
                    .panes
                    .graph_remote_input(
                        worker_grant,
                        worker_actor,
                        worker_lease,
                        worker_lane,
                        run,
                        text,
                        Instant::now() + Duration::from_secs(4),
                    )
                    .await
            });
            let outcome = {
                let closed = stream.when_closed();
                tokio::pin!(closed);
                tokio::select! { biased;
                    _ = &mut closed => return Err(Error::Closed),
                    outcome = worker => outcome.unwrap_or(sodashitsu_pty::InputWrite::Unknown),
                }
            };
            let response = match outcome {
                sodashitsu_pty::InputWrite::Written(_) => Response::Written { request_id },
                sodashitsu_pty::InputWrite::Unwritten => Response::Error {
                    request_id,
                    failure: Failure::Rejected,
                },
                sodashitsu_pty::InputWrite::Partial(_) => Response::Error {
                    request_id,
                    failure: Failure::Partial,
                },
                sodashitsu_pty::InputWrite::Unknown => Response::Error {
                    request_id,
                    failure: Failure::Unknown,
                },
            };
            send(&mut stream, response).await
        }
        Request::Tail {
            request_id,
            run,
            cause,
            lines,
        } => {
            let lane = DeliveryLane(Arc::new(Mutex::new(true)));
            let worker_shared = shared.clone();
            let worker_lane = lane.0.clone();
            let worker_grant = grant.clone();
            let worker_actor = weak.clone();
            let worker_lease = lease.clone();
            let worker = tokio::spawn(async move {
                worker_shared
                    .panes
                    .graph_remote_tail(
                        worker_grant,
                        worker_actor,
                        worker_lease,
                        worker_lane,
                        run,
                        cause,
                        false,
                        lines,
                        Instant::now() + Duration::from_secs(4),
                    )
                    .await
            });
            let outcome = {
                let closed = stream.when_closed();
                tokio::pin!(closed);
                tokio::select! { biased;
                    _ = &mut closed => return Err(Error::Closed),
                    outcome = worker => outcome.map_err(|_| Error::Closed)?,
                }
            };
            match outcome {
                Ok((scope, material)) => {
                    *slot.lock().map_err(|_| Error::Internal)? =
                        Some(ReplyProof::Tail(scope, material.pinned, material.output));
                    let text = material.lines.join("\n");
                    if text.len() > graph_agent::BODY_BYTES {
                        return Err(Error::ObservationLimit);
                    }
                    send(
                        &mut stream,
                        Response::Tail {
                            request_id,
                            run,
                            cause,
                            text,
                        },
                    )
                    .await
                }
                Err(_) => {
                    send(
                        &mut stream,
                        Response::Error {
                            request_id,
                            failure: Failure::Rejected,
                        },
                    )
                    .await
                }
            }
        }
        Request::ApprovalDeliver {
            request_id,
            offer_id,
            run,
            text,
        } => {
            return approval_recipient::run(
                stream, shared, grant, weak, lease, slot, fence, request_id, offer_id, run, text,
            )
            .await;
        }
        Request::ApprovalPrepare {
            request_id,
            offer_id,
            run,
            round,
            lines,
        } => {
            return approval_source::run(
                stream, shared, grant, weak, lease, slot, fence, request_id, offer_id, run, round,
                lines,
            )
            .await;
        }
        Request::Sample { .. }
        | Request::CatalogAck { .. }
        | Request::ApprovalArm { .. }
        | Request::ApprovalCommit { .. }
        | Request::ApprovalDecide { .. }
        | Request::ApprovalResult { .. } => Err(Error::InvalidInput),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::bridge::service_tests::Fixture;
    use uuid::Uuid;
    #[tokio::test]
    async fn watched_catalog_focus_race_keeps_readonly_frame_but_retires_one_shot_proof() {
        let f = Fixture::new().await;
        let shared = f.shared();
        let peer = f.peer().await;
        let link = Uuid::new_v4();
        let realm = f.realms.open(&peer.proof, link, Role::GraphAgent).unwrap();
        let actor = f.realms.actor(link, realm.realm_id).unwrap();
        let lease = shared
            .clients
            .register(&shared.auth, actor.secret().unwrap())
            .unwrap();
        let grant = lease.grant(&shared.auth).unwrap();
        let actor = actor.downgrade();
        let response = f.f.client.post(format!("{}/api/v1/workspace-operations", f.f.server.url())).header("cookie", &f.f.cookie)
            .json(&serde_json::json!({"op":"add_tab","workspace_id":f.f.workspace,"cwd":f.f.root.to_str().unwrap(),"shell":"/bin/cat"})).send().await.unwrap();
        assert_eq!(response.status(), 200);
        let source = shared.panes.source();
        let (document, revision) = source.current_with_revision().unwrap();
        let before = serde_json::to_value(catalog(&document, 1, 1).unwrap()).unwrap();
        let read_only = Mutex::new(None);
        let single = Mutex::new(Some(ReplyProof::Catalog(
            source.clone(),
            document,
            revision,
        )));
        assert_eq!(authorize(&grant, &actor, &read_only, || 1), Some(1));
        assert_eq!(authorize(&grant, &actor, &single, || 1), Some(1));
        let response =
            f.f.client
                .post(format!("{}/api/v1/workspace-operations", f.f.server.url()))
                .header("cookie", &f.f.cookie)
                .json(&serde_json::json!({"op":"focus_pane","pane_id":f.f.pane}))
                .send()
                .await
                .unwrap();
        assert_eq!(response.status(), 200);
        let (next, next_revision) = source.current_with_revision().unwrap();
        assert_ne!(revision, next_revision);
        assert_eq!(
            before,
            serde_json::to_value(catalog(&next, 1, 1).unwrap()).unwrap()
        );
        assert_eq!(authorize(&grant, &actor, &read_only, || 1), Some(1));
        assert_eq!(authorize(&grant, &actor, &single, || 1), None);
        drop((single, grant, lease, actor, shared));
        f.realms.close(link, realm.realm_id).unwrap();
        drop(peer);
        f.finish().await;
    }
}
