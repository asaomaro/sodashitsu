//! A single accepted download, pinned to a verified regular file and transport.
use super::*;
use crate::{
    auth::Secret,
    runtime::{
        bridge::{mux::PhysicalWrite, realm::Actor},
        transport::terminal_file::{Guard, WriteSlot},
    },
};
use axum::{
    body::{Body, Bytes},
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
};
use std::{io, task::Poll};

const WHOLE: Duration = Duration::from_secs(180);
struct Hold {
    owner: Owner,
    _permit: tokio::sync::OwnedSemaphorePermit,
}
struct Lease {
    hold: Arc<Hold>,
    file: Arc<sodashitsu_artifacts::SelectedFile>,
    io: Arc<sodashitsu_artifacts::IoOwner>,
    guard: Arc<Guard>,
    offset: u64,
    size: u64,
    complete: bool,
}
impl Drop for Lease {
    fn drop(&mut self) {
        if !self.complete {
            self.guard.cancel();
        }
    }
}
impl Lease {
    async fn next(mut self) -> Result<Option<(Bytes, Self)>, io::Error> {
        if self.offset == self.size {
            self.complete = true;
            return Ok(None);
        }
        if self.guard.snapshot().0 != "accepted" || self.hold.owner.publish(|| Ok(())).is_err() {
            self.guard.cancel();
            return Err(io::Error::other("download interrupted"));
        }
        let hold: Arc<dyn Send + Sync> = self.hold.clone();
        let bytes = match self
            .io
            .read_owned(self.file.clone(), self.offset, hold)
            .await
        {
            Ok(bytes) => bytes,
            Err(error) => {
                match error {
                    sodashitsu_artifacts::Error::Changed => self.guard.fail_with("changed"),
                    sodashitsu_artifacts::Error::Cancelled => self.guard.timeout(),
                    _ => self.guard.fail_with("io_failed"),
                }
                return Err(io::Error::other("download failed"));
            }
        };
        if bytes.is_empty() || bytes.len() as u64 > self.size - self.offset {
            self.guard.fail_with("changed");
            return Err(io::Error::other("download changed"));
        }
        if self.hold.owner.publish(|| Ok(())).is_err() {
            self.guard.cancel();
            return Err(io::Error::other("download interrupted"));
        }
        let n = bytes.len() as u64;
        if !self.guard.produced(n) {
            return Err(io::Error::other("download interrupted"));
        }
        self.offset += n;
        if self.offset == self.size {
            self.complete = true;
        }
        Ok(Some((Bytes::from(bytes), self)))
    }
}
impl Service {
    pub(in crate::runtime) async fn admit_download(
        self: &Arc<Self>,
        secret: Secret,
        actor: Option<&Actor>,
        id: Uuid,
        slot: WriteSlot,
    ) -> Result<Response, &'static str> {
        if self.stopping.load(Ordering::Acquire) {
            return Err("unavailable");
        }
        if let Some(actor) = actor {
            if !actor.downgrade().owns_terminal_session(&secret) {
                return Err("not_found");
            }
        }
        let verifier = crate::auth::verifier(&secret);
        let owner = {
            let mut records = self.records.lock().map_err(|_| "unavailable")?;
            records.expire(Instant::now());
            records
                .active
                .iter()
                .find(|r| {
                    r.id == id
                        && r.owner.caller.owner() == verifier
                        && match (&r.owner.actor, actor) {
                            (None, None) => true,
                            (Some(recorded), Some(actor)) => {
                                recorded.same_realm(&actor.downgrade())
                            }
                            _ => false,
                        }
                })
                .map(|r| r.owner.clone())
                .ok_or("not_found")?
        };
        let mut ws_cancel = owner.connection.cancellation().map_err(|_| "changed")?;
        let mut auth = owner.connection.memo_invalidations();
        let (resolved, purpose) = owner
            .publish(|| {
                let mut records = self.records.lock().map_err(|_| agents::Failure::Internal)?;
                records.expire(Instant::now());
                Ok(records
                    .active
                    .iter()
                    .find(|r| r.id == id && r.owner.same(&owner))
                    .map(|r| (r.resolved.clone(), r.purpose)))
            })
            .map_err(|_| "changed")?
            .ok_or("not_found")?;
        if purpose != Purpose::Download || !resolved.file {
            return Err("unsupported_kind");
        }
        if resolved.size > 256 * 1024 * 1024 {
            return Err("size_limit");
        }
        let stamp = resolved.stamp.ok_or("changed")?;
        let name = resolved
            .logical
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or("unavailable")?;
        let disposition =
            sodashitsu_protocol::terminal_files::attachment_header(name).ok_or("size_limit")?;
        let disposition = HeaderValue::from_str(&disposition).map_err(|_| "size_limit")?;
        let permit = self
            .downloads
            .clone()
            .try_acquire_owned()
            .map_err(|_| "busy")?;
        let hold = Arc::new(Hold {
            owner: owner.clone(),
            _permit: permit,
        });
        let io_hold: Arc<dyn Send + Sync> = hold.clone();
        let file = match self
            .io
            .open_absolute_owned(
                resolved.logical.clone(),
                resolved.canonical.clone(),
                stamp,
                resolved.ctime,
                io_hold,
            )
            .await
        {
            Ok(file) => file,
            Err(e) => {
                let code = match e {
                    sodashitsu_artifacts::Error::Changed => "changed",
                    sodashitsu_artifacts::Error::Busy => "busy",
                    sodashitsu_artifacts::Error::Cancelled => "timeout",
                    _ => "unavailable",
                };
                if matches!(code, "changed" | "timeout") {
                    self.fail_prepared(&owner, id, code);
                }
                return Err(code);
            }
        };
        let deadline = tokio::time::Instant::now() + WHOLE;
        let physical_hold = hold.clone();
        let physical = Arc::new(PhysicalWrite {
            deadline: Some(deadline),
            authorize: Box::new(move |poll: &mut dyn FnMut() -> Poll<io::Result<usize>>| {
                physical_hold.owner.publish(|| Ok(poll())).ok()
            }),
        });
        let guard = Guard::new(physical, resolved.size, deadline);
        owner
            .publish(|| {
                let mut records = self.records.lock().map_err(|_| agents::Failure::Internal)?;
                records.expire(Instant::now());
                if self.stopping.load(Ordering::Acquire) {
                    return Err(agents::Failure::Cancelled);
                }
                let i = records
                    .active
                    .iter()
                    .position(|r| {
                        r.id == id && r.owner.same(&owner) && r.purpose == Purpose::Download
                    })
                    .ok_or(agents::Failure::Changed)?;
                if !slot.arm(guard.clone()) {
                    return Err(agents::Failure::Busy);
                }
                if resolved.size == 0 && !guard.empty() {
                    return Err(agents::Failure::Internal);
                }
                let record = records.active.remove(i).unwrap();
                records.accepted.push_back(Accepted {
                    id,
                    key: OwnerKey::of(&record.owner),
                    progress: AcceptedProgress::Download(guard.clone()),
                });
                Ok(())
            })
            .map_err(|e| {
                if e == agents::Failure::Busy {
                    "busy"
                } else {
                    "changed"
                }
            })?;
        let monitored = owner.clone();
        let watched = guard.clone();
        tokio::spawn(async move {
            loop {
                if monitored.publish(|| Ok(())).is_err() {
                    watched.cancel();
                    return;
                }
                tokio::select! {
                    _ = watched.ended() => return,
                    _ = monitored.scope.run_ended() => { watched.cancel(); return; },
                    _ = monitored.scope.notice_workspace_ended() => { watched.cancel(); return; },
                    _ = async { if let Some(actor) = &monitored.actor { actor.ended().await } else { std::future::pending::<()>().await } } => { watched.cancel(); return; },
                    changed = ws_cancel.changed() => { if changed.is_err() || *ws_cancel.borrow() { watched.cancel(); return; } },
                    changed = auth.changed() => { if changed.is_err() { watched.cancel(); return; } },
                    _ = tokio::time::sleep_until(deadline) => { watched.timeout(); return; },
                }
            }
        });
        let lease = Lease {
            hold,
            file,
            io: self.io.clone(),
            guard,
            offset: 0,
            size: resolved.size,
            complete: resolved.size == 0,
        };
        let body = if resolved.size == 0 {
            Body::empty()
        } else {
            Body::from_stream(futures_util::stream::try_unfold(lease, Lease::next))
        };
        let mut response = body.into_response();
        let h = response.headers_mut();
        h.insert(
            header::CONTENT_LENGTH,
            HeaderValue::from_str(&resolved.size.to_string()).map_err(|_| "unavailable")?,
        );
        h.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        );
        h.insert(header::CONTENT_DISPOSITION, disposition);
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        h.insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        );
        h.insert(
            "x-content-type-options",
            HeaderValue::from_static("nosniff"),
        );
        h.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("sandbox; default-src 'none'"),
        );
        h.insert(header::CONNECTION, HeaderValue::from_static("close"));
        if actor.is_some() {
            h.insert(
                "soda-terminal-file-target",
                HeaderValue::from_str(&format!(
                    "{}/{}/{}",
                    owner.target.workspace_id, owner.target.pane_id, owner.target.run_id
                ))
                .map_err(|_| "unavailable")?,
            );
            h.insert(
                "soda-connection-id",
                HeaderValue::from_str(&owner.connection.id().to_string())
                    .map_err(|_| "unavailable")?,
            );
        }
        Ok(response)
    }
}
