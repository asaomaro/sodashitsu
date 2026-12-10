use super::*;
use crate::runtime::{
    bridge::{io, test_client},
    http::AgentHttpFixture,
};
use sodashitsu_machines::{
    control::Control,
    wire::{Decoder, Encoder},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
// Public Handle::request maps a dropped internal sender to OutcomeUnknown.
fn unknown(result: &std::result::Result<Result<Reply>, oneshot::error::RecvError>) -> bool {
    matches!(result, Err(_) | Ok(Err(Error::OutcomeUnknown)))
}
fn id() -> Uuid {
    sodashitsu_domain::new_id().unwrap()
}
async fn attach(f: &AgentHttpFixture) -> (Handle, WireOwner) {
    let (peer, caps, nonce, mux, owner, incoming) = test_client::attach(f.config.state_dir.clone())
        .await
        .unwrap();
    start_wire(peer, caps, nonce, mux, owner, incoming).unwrap()
}
async fn http(h: &Handle, r: &Ready) -> Vec<u8> {
    let mut stream = h.open(r.realm, ChannelKind::Http).await.unwrap();
    stream
        .write_all(
            b"GET /api/v1/state HTTP/1.1\r\nHost: machine.invalid\r\nConnection: close\r\n\r\n",
        )
        .await
        .unwrap();
    stream.shutdown().await.unwrap();
    let mut bytes = vec![];
    tokio::time::timeout(
        std::time::Duration::from_secs(2),
        stream.take(128 * 1024).read_to_end(&mut bytes),
    )
    .await
    .unwrap()
    .unwrap();
    bytes
}
fn pause(h: &Handle) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
    let (entered, ready) = oneshot::channel();
    let (release, wait) = oneshot::channel();
    assert!(
        h.hooks
            .lock()
            .unwrap()
            .replace(EventPause {
                entered,
                release: wait
            })
            .is_none()
    );
    (ready, release)
}
#[tokio::test]
async fn actual_b_realm_and_http_use_current_service_without_normal_credential_save_or_pty_stop() {
    let f = AgentHttpFixture::new().await;
    let saved = std::fs::read(f.config.state_dir.join("auth.json")).unwrap();
    let (h, mut owner) = attach(&f).await;
    let r = h.realm(Role::TerminalClient).await.unwrap();
    assert!(h.info().capabilities.iter().any(|c| c == "workspace-v1"));
    assert!(h.info().capabilities.iter().any(|c| c == "terminal-v1"));
    assert_eq!(r.peer, h.info.peer);
    let bytes = http(&h, &r).await;
    assert!(bytes.starts_with(b"HTTP/1.1 200"));
    assert!(String::from_utf8_lossy(&bytes).contains(&f.workspace.to_string()));
    h.close_realm(r.realm).await.unwrap();
    assert!(h.open(r.realm, ChannelKind::Http).await.is_err());
    h.stop();
    assert!(owner.wait().await.complete);
    assert!(h.is_closed());
    let current: serde_json::Value = f
        .client
        .get(format!("{}/api/v1/panes/{}/status", f.server.url(), f.pane))
        .header("cookie", &f.cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(current["run_id"], f.run.to_string());
    assert_eq!(
        std::fs::read(f.config.state_dir.join("auth.json")).unwrap(),
        saved
    );
    f.finish().await;
}
#[tokio::test]
async fn actual_b_definitive_role_error_releases_open_without_faulting_unrelated_channel() {
    let f = AgentHttpFixture::new().await;
    let (h, mut owner) = attach(&f).await;
    let summary = h.realm(Role::Summary).await.unwrap();
    let mut all_rejected = true;
    // More than the sixteen actual flow slots: a definitive Error must release
    // its reservation rather than leaking unopened channels until timeout.
    for _ in 0..17 {
        all_rejected &= matches!(
            h.open(summary.realm, ChannelKind::Http).await,
            Err(Error::Unauthorized)
        );
    }
    let terminal = h.realm(Role::TerminalClient).await.unwrap();
    let unrelated = if all_rejected {
        http(&h, &terminal).await.starts_with(b"HTTP/1.1 200")
    } else {
        false
    };
    let alive = !h.is_closed();
    h.close_realm(summary.realm).await.unwrap();
    h.close_realm(terminal.realm).await.unwrap();
    h.stop();
    let complete = owner.wait().await.complete;
    f.finish().await;
    assert!(all_rejected && unrelated && alive && complete);
}
#[tokio::test]
async fn same_actual_b_realm_resumes_fixed_token_on_new_connection_and_foreign_peer_is_not_sent_capability()
 {
    let f = AgentHttpFixture::new().await;
    let (h, mut owner) = attach(&f).await;
    let r = h.realm(Role::TerminalClient).await.unwrap();
    h.stop();
    assert!(owner.wait().await.complete);
    test_client::detached(&f.server, r.realm).await;
    let (next, mut next_owner) = attach(&f).await;
    assert_ne!(next.info.connection, h.info.connection);
    assert_eq!(next.info.peer, h.info.peer);
    let resumed = next.resume(&r).await.unwrap();
    assert_eq!(resumed.realm, r.realm);
    assert_eq!(resumed.role, r.role);
    assert!(resumed.token.matches(&r.token));
    assert!(resumed.remaining_ms <= r.remaining_ms);
    assert!(http(&next, &resumed).await.starts_with(b"HTTP/1.1 200"));
    let other = AgentHttpFixture::new().await;
    let (foreign, mut foreign_owner) = attach(&other).await;
    let denied = matches!(foreign.resume(&r).await, Err(Error::Conflict));
    let no_foreign_realm = test_client::count(&other.server) == 0;
    foreign.stop();
    assert!(foreign_owner.wait().await.complete);
    other.finish().await;
    next.close_realm(r.realm).await.unwrap();
    next.stop();
    assert!(next_owner.wait().await.complete);
    f.finish().await;
    assert!(denied && no_foreign_realm);
}
#[tokio::test]
async fn unobserved_actual_realm_ready_is_closed_with_its_owned_cleanup_request() {
    let f = AgentHttpFixture::new().await;
    let (h, mut owner) = attach(&f).await;
    let (ready, release) = pause(&h);
    let observer = h.submit(Wanted::Create(Role::TerminalClient)).unwrap();
    ready.await.unwrap();
    assert_eq!(test_client::count(&f.server), 1);
    drop(observer);
    let (cleanup_ready, cleanup_release) = pause(&h);
    release.send(()).unwrap();
    let gated = tokio::time::timeout(std::time::Duration::from_secs(2), cleanup_ready)
        .await
        .is_ok_and(|r| r.is_ok());
    let held = gated && test_client::count(&f.server) == 0 && h.slots.available_permits() == 31;
    let _ = cleanup_release.send(());
    let cleaned = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while test_client::count(&f.server) != 0 || h.slots.available_permits() != 32 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .is_ok();
    let alive = !h.is_closed();
    h.stop();
    let complete = owner.wait().await.complete;
    f.finish().await;
    assert!(
        held && cleaned && alive && complete,
        "late actual RealmReady must retain cleanup until B admission closes"
    );
}
#[tokio::test]
async fn unobserved_actual_opened_closes_its_real_b_virtual_transport_without_losing_link() {
    let f = AgentHttpFixture::new().await;
    let (h, mut owner) = attach(&f).await;
    let r = h.realm(Role::TerminalClient).await.unwrap();
    let before = f.server.shared.transport_slots.available_permits();
    let (ready, release) = pause(&h);
    let observer = h
        .submit(Wanted::Open {
            realm: r.realm,
            kind: ChannelKind::Http,
        })
        .unwrap();
    ready.await.unwrap();
    assert!(f.server.shared.transport_slots.available_permits() < before);
    drop(observer);
    release.send(()).unwrap();
    let cleaned = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while f.server.shared.transport_slots.available_permits() != before
            || h.slots.available_permits() != 32
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .is_ok();
    let alive = !h.is_closed();
    h.stop();
    let complete = owner.wait().await.complete;
    f.finish().await;
    assert!(
        cleaned && alive && complete,
        "late Opened must join actual virtual IO and preserve unrelated link"
    );
}

// Adversarial framing fixture only. Normal service acceptance above uses the
// actual B endpoint/kernel proof/Auth/realm; this peer grants no real service.
struct Raw {
    socket: UnixStream,
    decoder: Decoder,
    encoder: Encoder,
    nonce: Uuid,
}
impl Raw {
    async fn read(&mut self) -> sodashitsu_machines::wire::Frame {
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            io::read(&mut self.socket, &mut self.decoder),
        )
        .await
        .unwrap()
        .unwrap()
        .unwrap()
    }
    async fn send(&mut self, channel: Uuid, control: Control) {
        io::write(
            &mut self.socket,
            &mut self.encoder,
            control.kind(),
            channel,
            &control.encode().unwrap(),
        )
        .await
        .unwrap();
    }
}
fn raw() -> (Handle, WireOwner, Raw) {
    let (a, b) = UnixStream::pair().unwrap();
    let nonce = id();
    let peer = id();
    let (h, o, events) = mux::start(Box::new(a), nonce, Decoder::new(), Encoder::new()).unwrap();
    let (h, o) = start_wire(
        peer,
        vec!["workspace-v1".into(), "terminal-v1".into()],
        nonce,
        h,
        o,
        events,
    )
    .unwrap();
    (
        h,
        o,
        Raw {
            socket: b,
            decoder: Decoder::new(),
            encoder: Encoder::new(),
            nonce,
        },
    )
}
#[tokio::test]
async fn thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed()
 {
    let (h, mut owner, mut peer) = raw();
    let mut observers = vec![];
    for _ in 0..32 {
        observers.push(h.submit(Wanted::Create(Role::Summary)).unwrap());
    }
    for _ in 0..32 {
        assert!(matches!(
            peer.read().await.control().unwrap(),
            Control::RealmOpen { .. }
        ));
    }
    let limited = matches!(h.submit(Wanted::Create(Role::Summary)), Err(Error::Busy));
    h.stop();
    let closed = h.is_closed();
    let complete = owner.wait().await.complete;
    let mut unknown = true;
    for rx in observers {
        unknown &= matches!(rx.await, Ok(Err(Error::OutcomeUnknown)));
    }
    assert!(limited && closed && complete && unknown);
}
#[tokio::test]
async fn pending_control_deadline_closes_link_and_never_reports_unconfirmed_request_as_unexecuted()
{
    let (h, mut owner, mut peer) = raw();
    let mut observer = h.submit(Wanted::Create(Role::Summary)).unwrap();
    let _ = peer.read().await;
    tokio::time::pause();
    // Tokio timers have millisecond granularity; do not use the implementation
    // constant or let a paused clock auto-advance to a mutated later deadline.
    tokio::time::advance(std::time::Duration::from_millis(5002)).await;
    let mut timely = false;
    for _ in 0..64 {
        match observer.try_recv() {
            Ok(result) => {
                timely = matches!(result, Err(Error::OutcomeUnknown));
                break;
            }
            Err(oneshot::error::TryRecvError::Closed) => {
                timely = true;
                break;
            }
            Err(oneshot::error::TryRecvError::Empty) => tokio::task::yield_now().await,
        }
    }
    tokio::time::resume();
    h.stop();
    let complete = owner.wait().await.complete;
    assert!(timely && complete && h.is_closed());
}
#[tokio::test]
async fn unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption() {
    for wrong_request in [true, false] {
        let (h, mut owner, mut peer) = raw();
        let observer = h.submit(Wanted::Create(Role::Summary)).unwrap();
        let frame = peer.read().await;
        let Control::RealmOpen { request_id, .. } = frame.control().unwrap() else {
            panic!("open");
        };
        peer.send(
            peer.nonce,
            Control::RealmReady {
                request_id: if wrong_request { id() } else { request_id },
                role: if wrong_request {
                    Role::Summary
                } else {
                    Role::TerminalClient
                },
                realm_id: id(),
                resume_token: ResumeToken::from_bytes([31; 32]),
                remaining_ms: 1000,
            },
        )
        .await;
        let result = observer.await;
        h.stop();
        let complete = owner.wait().await.complete;
        assert!(unknown(&result) && complete && h.is_closed());
    }
}
#[tokio::test]
async fn mismatched_opened_request_and_channel_never_grant_either_pending_stream() {
    let (h, mut owner, mut peer) = raw();
    let realm = id();
    let first = h
        .submit(Wanted::Open {
            realm,
            kind: ChannelKind::Http,
        })
        .unwrap();
    let second = h
        .submit(Wanted::Open {
            realm,
            kind: ChannelKind::Http,
        })
        .unwrap();
    let a = peer.read().await;
    let b = peer.read().await;
    let Control::Open { request_id, .. } = a.control().unwrap() else {
        panic!("open");
    };
    peer.send(b.channel_id(), Control::Opened { request_id })
        .await;
    let first = first.await;
    let denied = unknown(&first);
    drop(first);
    h.stop();
    let complete = owner.wait().await.complete;
    assert!(denied && unknown(&second.await) && complete);
}
#[tokio::test]
async fn resumed_realm_cannot_replace_its_id_role_or_fixed_capability() {
    for variation in 0..3 {
        let (h, mut owner, mut peer) = raw();
        let realm = id();
        let token = ResumeToken::from_bytes([47; 32]);
        let first = h.submit(Wanted::Create(Role::TerminalClient)).unwrap();
        let request = peer.read().await;
        let Control::RealmOpen { request_id, .. } = request.control().unwrap() else {
            panic!("open");
        };
        peer.send(
            peer.nonce,
            Control::RealmReady {
                request_id,
                role: Role::TerminalClient,
                realm_id: realm,
                resume_token: token.clone(),
                remaining_ms: 1000,
            },
        )
        .await;
        let Reply::Ready(delivery) = first.await.unwrap().unwrap() else {
            panic!("ready");
        };
        let ready = delivery.adopt().unwrap();
        let second = h
            .submit(Wanted::Resume {
                realm: ready.realm,
                role: ready.role,
                token: ready.token,
            })
            .unwrap();
        let request = peer.read().await;
        let Control::RealmResume { request_id, .. } = request.control().unwrap() else {
            panic!("resume");
        };
        peer.send(
            peer.nonce,
            Control::RealmReady {
                request_id,
                role: if variation == 1 {
                    Role::Summary
                } else {
                    Role::TerminalClient
                },
                realm_id: if variation == 0 { id() } else { realm },
                resume_token: if variation == 2 {
                    ResumeToken::from_bytes([48; 32])
                } else {
                    token.clone()
                },
                remaining_ms: 900,
            },
        )
        .await;
        let result = second.await;
        h.stop();
        let complete = owner.wait().await.complete;
        assert!(unknown(&result) && complete);
    }
}

#[tokio::test]
async fn correlated_actual_opened_enables_stream_only_after_its_real_ack_adoption() {
    let (h, mut owner, mut peer) = raw();
    let observer = h
        .submit(Wanted::Open {
            realm: id(),
            kind: ChannelKind::Http,
        })
        .unwrap();
    let request = peer.read().await;
    let channel = request.channel_id();
    let Control::Open { request_id, .. } = request.control().unwrap() else {
        panic!("open");
    };
    peer.send(channel, Control::Opened { request_id }).await;
    let Reply::Stream(mut stream) = observer.await.unwrap().unwrap() else {
        panic!("stream");
    };
    let writable = matches!(
        tokio::time::timeout(
            std::time::Duration::from_millis(30),
            stream.write_all(b"owned bytes")
        )
        .await,
        Ok(Ok(()))
    );
    let bytes = if writable {
        let frame = peer.read().await;
        frame.kind() == sodashitsu_machines::wire::Kind::Data
            && frame.channel_id() == channel
            && frame.payload() == b"owned bytes"
    } else {
        false
    };
    drop(stream);
    h.stop();
    let complete = owner.wait().await.complete;
    assert!(
        writable && bytes && complete,
        "only actual correlated Opened may publish data credit"
    );
}

#[tokio::test]
async fn reply_held_until_after_absolute_deadline_is_never_adopted_even_before_timer_branch_runs() {
    let (h, mut owner, mut peer) = raw();
    let observer = h.submit(Wanted::Create(Role::Summary)).unwrap();
    let request = peer.read().await;
    let Control::RealmOpen { request_id, .. } = request.control().unwrap() else {
        panic!("open");
    };
    let (ready, release) = pause(&h);
    peer.send(
        peer.nonce,
        Control::RealmReady {
            request_id,
            role: Role::Summary,
            realm_id: id(),
            resume_token: ResumeToken::from_bytes([63; 32]),
            remaining_ms: 1000,
        },
    )
    .await;
    ready.await.unwrap();
    tokio::time::pause();
    tokio::time::advance(std::time::Duration::from_millis(5002)).await;
    release.send(()).unwrap();
    let result = observer.await;
    tokio::time::resume();
    h.stop();
    let complete = owner.wait().await.complete;
    assert!(
        unknown(&result) && complete,
        "expired matching reply must not resurrect an accepted request"
    );
}

#[tokio::test]
async fn buffered_unreceived_actual_realm_ready_retains_slot_and_closes_on_receiver_drop() {
    let f = AgentHttpFixture::new().await;
    let (h, mut owner) = attach(&f).await;
    let observer = h.submit(Wanted::Create(Role::TerminalClient)).unwrap();
    // is_empty observes the oneshot state without consuming/adopting the value.
    let buffered = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while observer.is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .is_ok();
    let retained =
        buffered && test_client::count(&f.server) == 1 && h.slots.available_permits() == 31;
    let (ready, release) = pause(&h);
    drop(observer);
    let gated = tokio::time::timeout(std::time::Duration::from_secs(2), ready)
        .await
        .is_ok_and(|r| r.is_ok());
    let held = gated && test_client::count(&f.server) == 0 && h.slots.available_permits() == 31;
    let _ = release.send(());
    let cleaned = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while h.slots.available_permits() != 32 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .is_ok();
    let alive = !h.is_closed();
    h.stop();
    let complete = owner.wait().await.complete;
    f.finish().await;
    assert!(
        retained && held && cleaned && alive && complete,
        "a buffered unreceived capability must own its actual cleanup"
    );
}

#[tokio::test]
async fn buffered_delivery_cannot_be_adopted_after_its_deadline_or_stop_request() {
    for expired in [true, false] {
        let (h, mut owner, mut peer) = raw();
        let observer = h.submit(Wanted::Create(Role::Summary)).unwrap();
        let request = peer.read().await;
        let Control::RealmOpen { request_id, .. } = request.control().unwrap() else {
            panic!("open");
        };
        let realm = id();
        peer.send(
            peer.nonce,
            Control::RealmReady {
                request_id,
                role: Role::Summary,
                realm_id: realm,
                resume_token: ResumeToken::from_bytes([79; 32]),
                remaining_ms: 10000,
            },
        )
        .await;
        while observer.is_empty() {
            tokio::task::yield_now().await;
        }
        if expired {
            tokio::time::pause();
            tokio::time::advance(std::time::Duration::from_millis(5002)).await;
        } else {
            h.stop();
        }
        let Reply::Ready(delivery) = observer.await.unwrap().unwrap() else {
            panic!("delivery");
        };
        let denied = matches!(delivery.adopt(), Err(Error::OutcomeUnknown));
        if expired {
            tokio::time::resume();
        }
        if expired && denied {
            let request = peer.read().await;
            let Control::RealmClose {
                request_id,
                realm_id,
            } = request.control().unwrap()
            else {
                panic!("cleanup");
            };
            assert_eq!(realm_id, realm);
            peer.send(
                peer.nonce,
                Control::RealmClosed {
                    request_id,
                    realm_id,
                },
            )
            .await;
        }
        h.stop();
        let complete = owner.wait().await.complete;
        assert!(denied && complete);
    }
}

#[tokio::test]
async fn actually_adopted_delivery_disarms_unreceived_cleanup_instead_of_closing_live_realm() {
    let (h, mut owner, mut peer) = raw();
    let observer = h.submit(Wanted::Create(Role::Summary)).unwrap();
    let request = peer.read().await;
    let Control::RealmOpen { request_id, .. } = request.control().unwrap() else {
        panic!("open");
    };
    peer.send(
        peer.nonce,
        Control::RealmReady {
            request_id,
            role: Role::Summary,
            realm_id: id(),
            resume_token: ResumeToken::from_bytes([95; 32]),
            remaining_ms: 10000,
        },
    )
    .await;
    let Reply::Ready(delivery) = observer.await.unwrap().unwrap() else {
        panic!("delivery");
    };
    let _owned = delivery.adopt().unwrap();
    let extra = tokio::time::timeout(
        std::time::Duration::from_millis(30),
        io::read(&mut peer.socket, &mut peer.decoder),
    )
    .await
    .is_ok();
    let returned = h.slots.available_permits() == 32;
    h.stop();
    let complete = owner.wait().await.complete;
    assert!(
        !extra && returned && complete,
        "actual adoption must transfer responsibility without queuing RealmClose"
    );
}

#[tokio::test]
async fn cleanup_expired_while_queued_seals_physical_link_instead_of_forgetting_owned_realm() {
    let (h, mut owner, mut peer) = raw();
    let observer = h.submit(Wanted::Create(Role::Summary)).unwrap();
    let request = peer.read().await;
    let Control::RealmOpen { request_id, .. } = request.control().unwrap() else {
        panic!("open");
    };
    peer.send(
        peer.nonce,
        Control::RealmReady {
            request_id,
            role: Role::Summary,
            realm_id: id(),
            resume_token: ResumeToken::from_bytes([111; 32]),
            remaining_ms: 10000,
        },
    )
    .await;
    while observer.is_empty() {
        tokio::task::yield_now().await;
    }
    tokio::time::pause();
    drop(observer); // Enqueue the actual cleanup while this task still runs.
    // Tokio advance changes the clock before yielding to the actor. This creates
    // an expired queued intent, not a timeout after the Close was already sent.
    tokio::time::advance(std::time::Duration::from_millis(5002)).await;
    for _ in 0..64 {
        if h.is_closed() {
            break;
        }
        tokio::task::yield_now().await;
    }
    let sealed = h.is_closed();
    tokio::time::resume();
    h.stop();
    let complete = owner.wait().await.complete;
    assert!(
        sealed && complete,
        "an expired owned Close must seal the link rather than disappear"
    );
}

#[tokio::test]
async fn explicit_realm_close_is_owned_even_when_its_observer_disappears_before_dispatch() {
    let (h, mut owner, mut peer) = raw();
    let realm = id();
    let observer = h.submit(Wanted::Close(realm)).unwrap();
    drop(observer);
    let frame = tokio::time::timeout(
        std::time::Duration::from_millis(30),
        io::read(&mut peer.socket, &mut peer.decoder),
    )
    .await;
    let mut forwarded = false;
    if let Ok(Ok(Some(frame))) = frame {
        if let Control::RealmClose {
            request_id,
            realm_id,
        } = frame.control().unwrap()
        {
            forwarded = realm_id == realm;
            peer.send(
                peer.nonce,
                Control::RealmClosed {
                    request_id,
                    realm_id,
                },
            )
            .await;
        }
    }
    h.stop();
    let complete = owner.wait().await.complete;
    assert!(
        forwarded && complete,
        "accepted revocation intent must survive observer drop before send"
    );
}

#[tokio::test]
async fn expired_queued_explicit_close_is_fail_closed_even_with_a_live_response_observer() {
    let (h, mut owner, _peer) = raw();
    let observer = h.submit(Wanted::Close(id())).unwrap();
    tokio::time::pause();
    tokio::time::advance(std::time::Duration::from_millis(5002)).await;
    for _ in 0..64 {
        if h.is_closed() {
            break;
        }
        tokio::task::yield_now().await;
    }
    let sealed = h.is_closed();
    tokio::time::resume();
    h.stop();
    let complete = owner.wait().await.complete;
    drop(observer);
    assert!(
        sealed && complete,
        "owned revocation is not an ordinary unsent caller query"
    );
}

#[tokio::test]
async fn rejected_explicit_revocation_keeps_known_error_but_seals_unconfirmed_realm_ownership() {
    let (h, mut owner, mut peer) = raw();
    let observer = h.submit(Wanted::Close(id())).unwrap();
    let request = peer.read().await;
    let Control::RealmClose { request_id, .. } = request.control().unwrap() else {
        panic!("close");
    };
    peer.send(
        peer.nonce,
        Control::Error {
            request_id,
            code: sodashitsu_machines::control::ErrorCode::Busy,
        },
    )
    .await;
    let result = observer.await;
    for _ in 0..64 {
        if h.is_closed() {
            break;
        }
        tokio::task::yield_now().await;
    }
    let sealed = h.is_closed();
    h.stop();
    let complete = owner.wait().await.complete;
    assert!(
        matches!(result, Ok(Err(Error::Busy))) && sealed && complete,
        "failed owned revocation must not leave a live unowned realm"
    );
}

#[tokio::test]
async fn late_buffered_resume_detaches_actual_b_without_revoking_the_original_realm() {
    let f = AgentHttpFixture::new().await;
    let (first, mut first_owner) = attach(&f).await;
    let original = first.realm(Role::TerminalClient).await.unwrap();
    first.stop();
    assert!(first_owner.wait().await.complete);
    test_client::detached(&f.server, original.realm).await;

    let (next, mut next_owner) = attach(&f).await;
    let reply = next
        .submit(Wanted::Resume {
            realm: original.realm,
            role: original.role,
            token: original.token.clone(),
        })
        .unwrap()
        .await
        .unwrap()
        .unwrap();
    let Reply::Ready(delivery) = reply else {
        panic!("actual resume must reach the buffered delivery");
    };
    tokio::time::pause();
    tokio::time::advance(DEADLINE).await;
    let expired = matches!(delivery.adopt(), Err(Error::OutcomeUnknown));
    tokio::time::resume();
    let detached_by_delivery = next.is_closed();
    // Always clean up the physical connection, including on regression.
    if !detached_by_delivery {
        tokio::time::timeout(std::time::Duration::from_secs(1), async {
            while next.available_requests() != REQUESTS {
                tokio::task::yield_now().await;
            }
        })
        .await
        .ok();
        next.stop();
    }
    assert!(next_owner.wait().await.complete);

    if detached_by_delivery {
        test_client::detached(&f.server, original.realm).await;
    }
    let (retry, mut retry_owner) = attach(&f).await;
    let resumed = retry.resume(&original).await;
    let preserved = if let Ok(ready) = resumed {
        let same = ready.realm == original.realm && ready.token.matches(&original.token);
        retry.close_realm(ready.realm).await.unwrap();
        same
    } else {
        false
    };
    retry.stop();
    assert!(retry_owner.wait().await.complete);
    f.finish().await;
    assert!(expired && detached_by_delivery && preserved);
}

// A deadline outside the synchronous lock acquisition catches re-entrant lane
// deadlocks; an async timeout on the same worker cannot do so.
#[tokio::test]
async fn remote_pair_shared_lane_is_atomic_and_never_relocks_itself() {
    use crate::runtime::machines::{graph_proof::RemoteProof, scope::Epoch};
    use sodashitsu_protocol::{
        agent_kind::AgentKind,
        graph_agent::{Evidence, MAX_AGE_MS, Run, Sample},
    };
    use std::{
        sync::{Arc, Mutex, mpsc},
        time::{Duration, Instant},
    };
    let (link, _owner, _peer) = raw();
    let epoch = Epoch::new(id()).unwrap();
    let lane = Arc::new(Mutex::new(true));
    let a_life = Arc::new(Mutex::new(true));
    let b_life = Arc::new(Mutex::new(true));
    let semaphore = Arc::new(tokio::sync::Semaphore::new(1));
    let sample = |pane_id| Sample {
        run: Run {
            workspace_id: id(),
            tab_id: id(),
            pane_id,
            run_id: id(),
            agent_id: id(),
        },
        evidence: Evidence::Idle,
        kind: AgentKind::Claude,
        completed: 0,
        approval_round: None,
        age_ms: 0,
        display: None,
    };
    let now = Instant::now();
    let a = RemoteProof::from_sample(
        epoch.clone(),
        link.clone(),
        lane.clone(),
        a_life.clone(),
        semaphore.clone(),
        &sample(id()),
        now,
        now,
    )
    .unwrap();
    let b = RemoteProof::from_sample(
        epoch.clone(),
        link.clone(),
        lane.clone(),
        b_life.clone(),
        semaphore.clone(),
        &sample(id()),
        now,
        now,
    )
    .unwrap();
    let (tx, rx) = mpsc::channel();
    let (a_thread, b_thread) = (a.clone(), b.clone());
    std::thread::spawn(move || {
        let _ = tx.send(a_thread.with_pair(&b_thread, || 42));
    });
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), Some(42));
    *b_life.lock().unwrap() = false;
    assert_eq!(a.with_pair(&b, || 42), None);
    *b_life.lock().unwrap() = true;
    *a_life.lock().unwrap() = false;
    assert_eq!(a.with_pair(&b, || 42), None);
    *a_life.lock().unwrap() = true;
    let old = Instant::now() - Duration::from_millis(MAX_AGE_MS);
    let expired = RemoteProof::from_sample(
        epoch.clone(),
        link.clone(),
        lane.clone(),
        a_life,
        semaphore.clone(),
        &sample(id()),
        old,
        old,
    )
    .unwrap();
    assert_eq!(a.with_pair(&expired, || 42), None);
    let wrong_lane = RemoteProof::from_sample(
        epoch.clone(),
        link,
        Arc::new(Mutex::new(true)),
        b_life,
        semaphore,
        &sample(id()),
        now,
        now,
    )
    .unwrap();
    assert_eq!(a.with_pair(&wrong_lane, || 42), None);
    epoch.invalidate();
    assert_eq!(a.with_pair(&b, || 42), None);
}

// Hold the second machine's sample lock past the first proof's deadline.
// Merely checking each proof before its lock wait permits an expired publish.
#[tokio::test]
async fn remote_pair_rechecks_first_expiry_after_second_lock_wait() {
    use crate::runtime::machines::{graph_proof::RemoteProof, scope::Epoch};
    use sodashitsu_protocol::{
        agent_kind::AgentKind,
        graph_agent::{Evidence, MAX_AGE_MS, Run, Sample},
    };
    use std::{
        sync::{Arc, Mutex, mpsc},
        time::{Duration, Instant},
    };
    let (first_link, _first_owner, _first_peer) = raw();
    let (second_link, _second_owner, _second_peer) = raw();
    let first_life = Arc::new(Mutex::new(true));
    let second_life = Arc::new(Mutex::new(true));
    let sample = |age_ms| Sample {
        run: Run {
            workspace_id: id(),
            tab_id: id(),
            pane_id: id(),
            run_id: id(),
            agent_id: id(),
        },
        evidence: Evidence::Idle,
        kind: AgentKind::Claude,
        completed: 0,
        approval_round: None,
        age_ms,
        display: None,
    };
    let now = Instant::now();
    let first = RemoteProof::from_sample(
        Epoch::new(Uuid::from_u128(1)).unwrap(),
        first_link,
        Arc::new(Mutex::new(true)),
        first_life.clone(),
        Arc::new(tokio::sync::Semaphore::new(1)),
        &sample(MAX_AGE_MS - 500),
        now,
        now,
    )
    .unwrap();
    let second = RemoteProof::from_sample(
        Epoch::new(Uuid::from_u128(2)).unwrap(),
        second_link,
        Arc::new(Mutex::new(true)),
        second_life.clone(),
        Arc::new(tokio::sync::Semaphore::new(1)),
        &sample(0),
        now,
        now,
    )
    .unwrap();
    let held = second_life.lock().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(first.with_pair(&second, || 42));
    });
    let until = Instant::now() + Duration::from_millis(400);
    loop {
        if first_life.try_lock().is_err() {
            break;
        }
        assert!(
            Instant::now() < until,
            "first proof was not locked before expiry"
        );
        std::thread::yield_now();
    }
    std::thread::sleep(Duration::from_millis(550));
    drop(held);
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), None);
}

#[tokio::test]
async fn approval_origin_requires_same_lane_epoch_link_lifetime_and_complete_run() {
    use crate::runtime::machines::{graph_proof::RemoteProof, scope::Epoch};
    use sodashitsu_protocol::{
        agent_kind::AgentKind,
        graph_agent::{Evidence, MAX_AGE_MS, Run, Sample},
    };
    use std::{
        sync::{Arc, Mutex},
        time::{Duration, Instant},
    };
    let (link, _owner, _peer) = raw();
    let (other_link, _other_owner, _other_peer) = raw();
    let epoch = Epoch::new(id()).unwrap();
    let lane = Arc::new(Mutex::new(true));
    let life = Arc::new(Mutex::new(true));
    let tail_lock = Arc::new(tokio::sync::Semaphore::new(1));
    let sample = Sample {
        run: Run {
            workspace_id: id(),
            tab_id: id(),
            pane_id: id(),
            run_id: id(),
            agent_id: id(),
        },
        evidence: Evidence::Blocked,
        kind: AgentKind::Claude,
        completed: 0,
        approval_round: Some(1),
        age_ms: 0,
        display: None,
    };
    let now = Instant::now();
    let old = now - Duration::from_millis(MAX_AGE_MS);
    let original = RemoteProof::from_sample(
        epoch.clone(),
        link.clone(),
        lane.clone(),
        life.clone(),
        tail_lock.clone(),
        &sample,
        old,
        old,
    )
    .unwrap();
    let fresh = RemoteProof::from_sample(
        epoch.clone(),
        link.clone(),
        lane.clone(),
        life.clone(),
        tail_lock.clone(),
        &sample,
        now,
        now,
    )
    .unwrap();
    assert!(original.same_approval_origin(&fresh));
    assert!(original.with_current(|| ()).is_none());
    assert!(fresh.with_current(|| ()).is_some());
    let changed = |sample: &Sample,
                   epoch: Epoch,
                   link: Handle,
                   lane: Arc<Mutex<bool>>,
                   life: Arc<Mutex<bool>>| {
        RemoteProof::from_sample(epoch, link, lane, life, tail_lock.clone(), sample, now, now)
            .unwrap()
    };
    for field in 0..5 {
        let mut candidate = sample.clone();
        match field {
            0 => candidate.run.workspace_id = id(),
            1 => candidate.run.tab_id = id(),
            2 => candidate.run.pane_id = id(),
            3 => candidate.run.run_id = id(),
            _ => candidate.run.agent_id = id(),
        }
        assert!(!original.same_approval_origin(&changed(
            &candidate,
            epoch.clone(),
            link.clone(),
            lane.clone(),
            life.clone()
        )));
    }
    assert!(!original.same_approval_origin(&changed(
        &sample,
        Epoch::new(epoch.machine()).unwrap(),
        link.clone(),
        lane.clone(),
        life.clone()
    )));
    assert!(!original.same_approval_origin(&changed(
        &sample,
        epoch.clone(),
        other_link,
        lane.clone(),
        life.clone()
    )));
    assert!(!original.same_approval_origin(&changed(
        &sample,
        epoch.clone(),
        link.clone(),
        Arc::new(Mutex::new(true)),
        life.clone()
    )));
    assert!(!original.same_approval_origin(&changed(
        &sample,
        epoch.clone(),
        link,
        lane,
        Arc::new(Mutex::new(true))
    )));
    *life.lock().unwrap() = false;
    assert!(fresh.with_current(|| ()).is_none());
}
