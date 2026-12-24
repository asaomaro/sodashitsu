//! Receive one sequential upload without releasing the actual file or its permit.
use super::*;
use crate::runtime::{panes::Source, work_binding::Project};
use sodashitsu_protocol::agent_transfer::{
    ImportChunk, ImportStart, Install, MemoryName, archive_directory,
};
use tokio::sync::oneshot;

fn write_all_at_compat(
    file: &std::fs::File,
    mut buf: &[u8],
    mut offset: u64,
) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        let _ = (&mut buf, &mut offset);
        file.write_all_at(buf, offset)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;
        while !buf.is_empty() {
            let n = file.seek_write(buf, offset)?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "failed to write whole buffer",
                ));
            }
            buf = &buf[n..];
            offset += n as u64;
        }
        Ok(())
    }
}

struct Incoming {
    file: File,
    project: Project,
    manifest: Manifest,
    _slot: OwnedSemaphorePermit,
    _finished: oneshot::Sender<()>,
}

#[derive(Clone, Default)]
struct Cursor {
    resource: usize,
    offset: u64,
    absolute: u64,
}

impl Cursor {
    fn check(&self, manifest: &Manifest, part: &ImportChunk) -> Result<()> {
        let Some((name, size)) = self.resource(manifest) else {
            return Err(agents::Failure::Invalid.into());
        };
        if part.position.memory.as_ref() != name
            || part.position.offset != self.offset
            || part.bytes.is_empty()
            || self.offset + part.bytes.len() as u64 > size
        {
            return Err(agents::Failure::Invalid.into());
        }
        Ok(())
    }

    fn resource<'a>(&self, manifest: &'a Manifest) -> Option<(Option<&'a MemoryName>, u64)> {
        match self.resource {
            0 => Some((None, manifest.bytes)),
            index => manifest
                .memories
                .get(index - 1)
                .map(|memory| (Some(&memory.name), memory.bytes)),
        }
    }

    fn advance(&mut self, manifest: &Manifest, count: usize) -> u64 {
        self.offset += count as u64;
        self.absolute += count as u64;
        let next = self.offset;
        while self
            .resource(manifest)
            .is_some_and(|(_, size)| self.offset == size)
        {
            self.resource += 1;
            self.offset = 0;
        }
        next
    }
}

#[derive(Clone)]
pub(super) struct Upload {
    owner: Uuid,
    expires: Instant,
    incoming: Arc<Incoming>,
    cursor: Cursor,
}

pub(in crate::runtime) struct PreparedUpload {
    id: Uuid,
    owner: Uuid,
    incoming: Arc<Incoming>,
    finished: oneshot::Receiver<()>,
}

pub(in crate::runtime) struct UploadWatch {
    id: Uuid,
    owner: Uuid,
    expires: Instant,
}

impl PreparedUpload {
    pub(in crate::runtime) fn encode(&self, request: u32) -> String {
        serde_json::json!({"id":request,"result":{
            "id":self.id,
            "directory":archive_directory(self.incoming.manifest.source_pane_id, self.id),
        }})
        .to_string()
    }
}

pub(in crate::runtime) struct UploadedPart {
    id: Uuid,
    upload: Upload,
    offset: u64,
}

pub(in crate::runtime) struct FinishedUpload {
    id: Uuid,
    project: Project,
    manifest: Manifest,
}

impl FinishedUpload {
    pub(in crate::runtime) fn directory(&self) -> String {
        archive_directory(self.manifest.source_pane_id, self.id)
    }

    pub(in crate::runtime) fn project_for(&self, install: &Install) -> Result<Project> {
        if self.id != install.receipt_id {
            return Err(agents::Failure::NotFound.into());
        }
        if self.project.target().0 != install.target.workspace_id
            || self.project.as_str() != install.target.expected_folder
            || self.manifest != install.target.manifest
        {
            return Err(agents::Failure::Changed.into());
        }
        Ok(self.project.clone())
    }
}

impl UploadedPart {
    pub(in crate::runtime) fn encode(&self, request: u32) -> String {
        serde_json::json!({"id":request,"result":{"offset":self.offset}}).to_string()
    }
}

pub(super) fn gate<T>(
    project: &Project,
    source: &Source,
    owner: &Owner,
    apply: impl FnOnce() -> Result<T>,
) -> Result<T> {
    source
        .with_workspace_epochs(&[project.target()], |_| owner.publish(apply))
        .map_err(agents::runtime)?
}

impl Broker {
    pub(in crate::runtime) async fn prepare_upload(
        &self,
        owner: &Owner,
        source: Source,
        start: ImportStart,
        deadline: Instant,
    ) -> Result<PreparedUpload> {
        if !cfg!(target_env = "gnu") {
            return Err(Failure::Unsupported);
        }
        let slot = self.reserve(owner)?;
        let owner_id = owner.id();
        let id = sodashitsu_domain::new_id().map_err(|_| agents::Failure::Internal)?;
        let files = self.files.clone();
        #[cfg(test)]
        let pause = self.pause_upload_start.lock().unwrap().take();
        self.snapshot_io(owner, None, deadline, move |context| {
            #[cfg(test)]
            if let Some(pause) = pause {
                pause.block();
            }
            let project = match Project::capture(
                context,
                &source,
                start.workspace_id,
                Some(&start.expected_folder),
            ) {
                Ok(project) => project,
                Err(Error::Unavailable) => {
                    return Err(PersistError::new(Kind::TimedOut, Stage::Prepare));
                }
                Err(error) => return Ok(Err(agents::runtime(error).into())),
            };
            let parent = files
                .checked_parent(context)
                .map_err(|_| PersistError::new(Kind::ParentChanged, Stage::Prepare))?;
            let file = parent.anonymous_file(context)?;
            let (signal, finished) = oneshot::channel();
            let incoming = Arc::new(Incoming {
                file,
                project,
                manifest: start.manifest,
                _slot: slot,
                _finished: signal,
            });
            Ok(Ok(PreparedUpload {
                id,
                owner: owner_id,
                incoming,
                finished,
            }))
        })
        .await?
    }

    pub(in crate::runtime) fn register_upload(
        &self,
        owner: &Owner,
        source: &Source,
        prepared: &PreparedUpload,
        deadline: Instant,
        accept: impl FnOnce() -> Result<()>,
    ) -> Result<UploadWatch> {
        if prepared.owner != owner.id() {
            return Err(agents::Failure::NotFound.into());
        }
        #[cfg(all(test, target_env = "gnu"))]
        let pause = self.pause_upload_registration.lock().unwrap().take();
        gate(&prepared.incoming.project, source, owner, || {
            #[cfg(all(test, target_env = "gnu"))]
            if let Some(pause) = pause {
                pause.block();
            }
            let mut uploads = self.uploads.lock().map_err(|_| agents::Failure::Internal)?;
            let now = Instant::now();
            if now >= deadline {
                return Err(Failure::TimedOut);
            }
            let expires = now + LIFETIME;
            let upload = Upload {
                owner: owner.id(),
                expires,
                incoming: prepared.incoming.clone(),
                cursor: Cursor::default(),
            };
            Self::place_upload(&mut uploads, prepared.id, &upload, accept)?;
            Ok(UploadWatch {
                id: prepared.id,
                owner: prepared.owner,
                expires,
            })
        })
    }

    fn store_upload(
        &self,
        id: Uuid,
        upload: &Upload,
        deadline: Instant,
        accept: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let mut uploads = self.uploads.lock().map_err(|_| agents::Failure::Internal)?;
        check_time(upload.expires, deadline)?;
        Self::place_upload(&mut uploads, id, upload, accept)
    }

    fn place_upload(
        uploads: &mut BTreeMap<Uuid, Upload>,
        id: Uuid,
        upload: &Upload,
        accept: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let std::collections::btree_map::Entry::Vacant(entry) = uploads.entry(id) else {
            return Err(agents::Failure::Internal.into());
        };
        entry.insert(upload.clone());
        if let Err(error) = accept() {
            uploads.remove(&id);
            return Err(error);
        }
        // The caller retains the Arc across the gate and the failed send.
        Ok(())
    }

    pub(in crate::runtime) fn watch_upload(
        self: &Arc<Self>,
        owner: &Owner,
        prepared: PreparedUpload,
        watch: UploadWatch,
    ) {
        let Ok(mut closed) = owner.connection().cancellation() else {
            self.retire_upload(watch);
            return;
        };
        let attachment = owner.attachment.clone();
        let finished = prepared.finished;
        let broker = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::select! {
                _ = time::sleep_until(watch.expires) => {}
                _ = async { let _ = closed.wait_for(|closed| *closed).await; } => {}
                _ = Owner::attachment_ended(attachment.as_ref()) => {}
                _ = finished => return,
            }
            if let Some(broker) = broker.upgrade() {
                broker.retire_upload(watch);
            }
        });
    }

    fn retire_upload(&self, watch: UploadWatch) {
        let removed = self.uploads.lock().ok().map(|mut uploads| {
            if uploads
                .get(&watch.id)
                .is_some_and(|entry| entry.owner == watch.owner && entry.expires == watch.expires)
            {
                uploads.remove(&watch.id)
            } else {
                None
            }
        });
        if removed.is_none() {
            self.clients.fault();
        }
        drop(removed);
    }

    pub(super) fn remove_owner_uploads(&self, owner: Uuid) {
        let removed = self.uploads.lock().ok().map(|mut uploads| {
            let ids: Vec<_> = uploads
                .iter()
                .filter_map(|(id, entry)| (entry.owner == owner).then_some(*id))
                .collect();
            ids.into_iter()
                .filter_map(|id| uploads.remove(&id))
                .collect::<Vec<_>>()
        });
        if removed.is_none() {
            self.clients.fault();
        }
        drop(removed);
    }

    fn take_upload(
        &self,
        owner: &Owner,
        id: Uuid,
        deadline: Instant,
        check: impl FnOnce(&Upload) -> Result<()>,
    ) -> Result<Upload> {
        if !owner.connection().belongs_to(&self.clients) {
            return Err(agents::Failure::Unauthorized.into());
        }
        owner.publish(|| {
            let mut uploads = self.uploads.lock().map_err(|_| agents::Failure::Internal)?;
            let std::collections::btree_map::Entry::Occupied(entry) = uploads.entry(id) else {
                return Err(agents::Failure::NotFound.into());
            };
            if entry.get().owner != owner.id() {
                return Err(agents::Failure::NotFound.into());
            }
            check_time(entry.get().expires, deadline)?;
            check(entry.get())?;
            Ok(entry.remove())
        })
    }

    fn restore_if_pool_busy<T>(
        &self,
        owner: &Owner,
        id: Uuid,
        original: &Upload,
        deadline: Instant,
        result: Result<T>,
    ) -> Result<T> {
        if matches!(result, Err(Failure::Agent(agents::Failure::Busy))) {
            // A failed submission never ran the worker or changed the file.
            owner.publish(|| self.store_upload(id, original, deadline, || Ok(())))?;
        }
        result
    }

    pub(in crate::runtime) async fn upload_part(
        &self,
        owner: &Owner,
        part: ImportChunk,
        deadline: Instant,
    ) -> Result<UploadedPart> {
        let id = part.position.id;
        let mut upload = self.take_upload(owner, id, deadline, |entry| {
            entry.cursor.check(&entry.incoming.manifest, &part)
        })?;
        let expires = upload.expires;
        let original = upload.clone();
        #[cfg(test)]
        let pause = self.pause_upload_part.lock().unwrap().take();
        #[cfg(test)]
        let fail_write = self
            .fail_upload_write
            .swap(false, std::sync::atomic::Ordering::AcqRel);
        let result = self
            .snapshot_io(owner, None, deadline.min(expires), move |context| {
                #[cfg(test)]
                if let Some(pause) = pause {
                    pause.block();
                }
                context.ensure_live()?;
                #[cfg(test)]
                if fail_write {
                    write_all_at_compat(
                        &upload.incoming.file,
                        &part.bytes[..1],
                        upload.cursor.absolute,
                    )
                    .map_err(|e| PersistError::from_io(e, Stage::Prepare))?;
                    return Err(PersistError::from_io(
                        std::io::Error::from_raw_os_error(5),
                        Stage::Prepare,
                    ));
                }
                write_all_at_compat(&upload.incoming.file, &part.bytes, upload.cursor.absolute)
                    .map_err(|e| PersistError::from_io(e, Stage::Prepare))?;
                context.ensure_live()?;
                let offset = upload
                    .cursor
                    .advance(&upload.incoming.manifest, part.bytes.len());
                Ok(UploadedPart { id, upload, offset })
            })
            .await;
        let result = self.restore_if_pool_busy(owner, id, &original, deadline, result);
        map_expiry(result, expires, deadline)
    }

    pub(in crate::runtime) fn publish_upload_part(
        &self,
        owner: &Owner,
        part: &UploadedPart,
        deadline: Instant,
        accept: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        if part.upload.owner != owner.id() {
            return Err(agents::Failure::NotFound.into());
        }
        owner.publish(|| self.store_upload(part.id, &part.upload, deadline, accept))
    }

    pub(in crate::runtime) async fn finish_upload(
        &self,
        owner: &Owner,
        source: Source,
        id: Uuid,
        deadline: Instant,
    ) -> Result<FinishedUpload> {
        let upload = self.take_upload(owner, id, deadline, |entry| {
            if entry.cursor.resource(&entry.incoming.manifest).is_some() {
                return Err(agents::Failure::Invalid.into());
            }
            Ok(())
        })?;
        let expires = upload.expires;
        let original = upload.clone();
        let authority = owner.clone();
        #[cfg(test)]
        if let Some(observer) = self.observe_upload_peer.lock().unwrap().take() {
            let actor = owner
                .attachment()
                .cloned()
                .expect("isolated OpenSSH attachment");
            let _ = observer.send(actor);
        }
        #[cfg(test)]
        let pause = self.pause_upload_finish.lock().unwrap().take();
        #[cfg(test)]
        let after_claim = self.pause_upload_after_claim.lock().unwrap().take();
        #[cfg(test)]
        let fail_sync = self
            .fail_upload_sync
            .swap(false, std::sync::atomic::Ordering::AcqRel);
        let result = self
            .wait_io(
                owner,
                None,
                deadline.min(expires),
                IoMode::Durable,
                move |context| {
                    let incoming = upload.incoming;
                    let mut denied = None;
                    let accept = |claim: &mut dyn FnMut() -> sodashitsu_persist::Result<()>| {
                        #[cfg(test)]
                        if let Some(pause) = pause {
                            pause.block();
                        }
                        match gate(&incoming.project, &source, &authority, || Ok(claim())) {
                            Ok(claimed) => claimed,
                            Err(error) => {
                                denied = Some(error);
                                Err(PersistError::new(Kind::ConditionChanged, Stage::Commit))
                            }
                        }
                    };
                    let applied = archive::save(
                        context,
                        &incoming.project,
                        id,
                        &incoming.manifest,
                        &incoming.file,
                        accept,
                        #[cfg(test)]
                        || {
                            if let Some(pause) = after_claim {
                                pause.block();
                            }
                        },
                        #[cfg(test)]
                        || {
                            if fail_sync {
                                Err(PersistError::from_io(
                                    std::io::Error::from_raw_os_error(5),
                                    Stage::Commit,
                                ))
                            } else {
                                Ok(())
                            }
                        },
                    );
                    if let Some(error) = denied {
                        return Ok(Err(error));
                    }
                    applied?;
                    Ok(Ok(FinishedUpload {
                        id,
                        project: incoming.project.clone(),
                        manifest: incoming.manifest.clone(),
                    }))
                },
            )
            .await;
        let result = self.restore_if_pool_busy(owner, id, &original, deadline, result);
        map_expiry(result, expires, deadline)?
    }
}

fn check_time(expires: Instant, deadline: Instant) -> Result<()> {
    let now = Instant::now();
    if expires <= deadline && now >= expires {
        return Err(agents::Failure::NotFound.into());
    }
    if now >= deadline {
        return Err(Failure::TimedOut);
    }
    Ok(())
}

fn map_expiry<T>(result: Result<T>, expires: Instant, deadline: Instant) -> Result<T> {
    if matches!(result, Err(Failure::TimedOut)) && expires <= deadline && Instant::now() >= expires
    {
        Err(agents::Failure::NotFound.into())
    } else {
        result
    }
}

#[cfg(all(test, target_env = "gnu"))]
mod tests;
