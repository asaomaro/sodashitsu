use super::project_read::{ProjectAccess, SCAN_FINAL_RESERVE};
use super::{Actor, Broker, Error, Record, Records, Result};
use sodashitsu_persist::operation::Context;
use sodashitsu_tasks::machine_operator::project_skill::{Inspection, Operation, Reply, Request};
use sodashitsu_work_inspection::{self as core, Catalogue, Expiry, Id, limits};
use sodashitsu_workspace_files::{self as files, ProjectSpec};
use std::sync::Arc;
#[cfg(test)]
use std::time::Instant;

pub(in crate::runtime::tasks::operator) struct Entry {
    id: Id,
    expires: u64,
    catalogue: Arc<Catalogue>,
}

impl Entry {
    fn current(&self, id: Id, now: u64) -> bool {
        self.id == id && now < self.expires
    }
}

struct Prepared {
    access: ProjectAccess,
    reply: Reply,
    replacement: Option<(Option<Id>, Entry)>,
}

impl Broker {
    pub(in crate::runtime) async fn encoded_operator_skill(
        self: &Arc<Self>,
        actor: &Actor,
        request: &Request,
    ) -> Result<String> {
        // Keep uncommitted catalogues and encoded replies bounded between I/O phases.
        let _publication = self
            .operator_io
            .skill_publications
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        let prepared = self.prepare_operator_skill(actor, request).await?;
        let encoded = prepared
            .reply
            .encode_for(request)
            .map_err(|error| match error {
                sodashitsu_tasks::Error::Limit => Error::ResourceLimit,
                _ => Error::Internal,
            })?;
        #[cfg(test)]
        self.pause_encoded_skill_reply().await;
        if !actor.current() {
            return Err(Error::Unauthorized);
        }
        self.publish_skill(
            prepared.access,
            prepared.reply.inspection.catalogue_id(),
            prepared.replacement,
        )
        .await?;
        if !actor.current() {
            return Err(Error::Unauthorized);
        }
        Ok(encoded)
    }

    async fn prepare_operator_skill(
        self: &Arc<Self>,
        actor: &Actor,
        request: &Request,
    ) -> Result<Prepared> {
        let access = self.skill_access(actor, request)?;
        let (inspection, replacement) = match &request.operation {
            Operation::List(kind) => {
                let kind = *kind;
                let previous = self.with_target(&access.check.target, |records| {
                    let record = access.current_record(self, records)?;
                    Ok(record.skill_catalogue.as_ref().map(|entry| entry.id))
                })?;
                let cutoff = access.deadline - 2 * SCAN_FINAL_RESERVE;
                let catalogue = Arc::new(
                    self.observe_skill_project(&access, move |ctx, project| {
                        core::inspect_fixed(ctx, project, kind, cutoff)
                    })
                    .await?,
                );
                let id = new_id()?;
                let workspace = Id::parse(&request.query.workspace_id.to_string())
                    .map_err(|_| Error::Internal)?;
                let (expiry, expires) = self.with_target(&access.check.target, |records| {
                    let now = self.now();
                    let expires = access
                        .current_record(self, records)?
                        .expires
                        .min(now.saturating_add(limits::TTL_MS));
                    let utc = self
                        .clock
                        .utc_ms()
                        .saturating_add(expires.saturating_sub(now));
                    Ok((Expiry::new(utc).map_err(|_| Error::Internal)?, expires))
                })?;
                let listing = catalogue
                    .reply(id, workspace, expiry)
                    .map_err(inspection_error)?;
                let entry = Entry {
                    id,
                    expires,
                    catalogue,
                };
                (Inspection::Listed(listing), Some((previous, entry)))
            }
            Operation::Read(selection) => {
                let id = *selection.catalogue_id();
                let catalogue = self.with_target(&access.check.target, |records| {
                    let now = self.now();
                    let record = access.current_record(self, records)?;
                    current_catalogue(record, id, now).map(|entry| Arc::clone(&entry.catalogue))
                })?;
                let selection = selection.clone();
                let read = self
                    .observe_skill_project(&access, move |ctx, _| {
                        core::read(ctx, &catalogue, &selection)
                    })
                    .await?;
                (Inspection::Read(read), None)
            }
        };
        Ok(Prepared {
            access,
            reply: Reply::new(request.query, inspection),
            replacement,
        })
    }

    #[cfg(test)]
    pub(in crate::runtime::tasks) async fn machine_operator_skill(
        self: &Arc<Self>,
        actor: &Actor,
        request: &Request,
    ) -> Result<Reply> {
        let prepared = self.prepare_operator_skill(actor, request).await?;
        if prepared.replacement.is_some() {
            self.publish_skill(
                prepared.access,
                prepared.reply.inspection.catalogue_id(),
                prepared.replacement,
            )
            .await?;
        }
        Ok(prepared.reply)
    }

    #[cfg(test)]
    pub(in crate::runtime::tasks) fn skill_catalogues_for_test(
        &self,
    ) -> Vec<(sodashitsu_tasks::Id, Id, u64, usize)> {
        self.records
            .lock()
            .unwrap()
            .operators
            .iter()
            .filter_map(|(request, record)| {
                let entry = record.skill_catalogue.as_ref()?;
                Some((
                    *request,
                    entry.id,
                    entry.expires,
                    entry.catalogue.logical_bytes(),
                ))
            })
            .collect()
    }

    async fn observe_skill_project<T: Send + 'static>(
        self: &Arc<Self>,
        access: &ProjectAccess,
        observe: impl FnOnce(&Context, ProjectSpec) -> core::Result<T> + Send + 'static,
    ) -> Result<T> {
        #[cfg(test)]
        let broker = self.clone();
        self.observe_operator_project(access, SCAN_FINAL_RESERVE, move |ctx, root, expected| {
            files::with_scoped_project_spec(ctx, root, expected, |ctx, project| {
                let result = observe(ctx, project);
                #[cfg(test)]
                broker.pause_operator_observation();
                result
            })
        })
        .await
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_next_skill_reply_after_encoding(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        use super::super::super::tests::ResponsePause;

        let (entered, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = tokio::sync::oneshot::channel();
        assert!(
            self.operator_skill_reply_pause
                .lock()
                .unwrap()
                .replace(ResponsePause { entered, release })
                .is_none()
        );
        (observed, resume)
    }

    #[cfg(test)]
    async fn pause_encoded_skill_reply(&self) {
        let pause = self.operator_skill_reply_pause.lock().unwrap().take();
        if let Some(pause) = pause {
            let _ = pause.entered.send(());
            let _ = pause.release.await;
        }
    }

    fn skill_access(&self, actor: &Actor, request: &Request) -> Result<ProjectAccess> {
        let query = request.query;
        self.project_file_access(
            actor,
            query.workspace_id,
            query.request_id,
            query.run_id,
            &request.claim,
        )
    }

    #[cfg(test)]
    pub(in crate::runtime::tasks) async fn confirm_operator_skill_reply(
        self: &Arc<Self>,
        actor: &Actor,
        request: &Request,
        id: Id,
        deadline: Instant,
    ) -> Result<()> {
        let mut access = self.skill_access(actor, request)?;
        access.deadline = access.deadline.min(deadline);
        self.publish_skill(access, id, None).await
    }

    async fn publish_skill(
        self: &Arc<Self>,
        access: ProjectAccess,
        id: Id,
        replacement: Option<(Option<Id>, Entry)>,
    ) -> Result<()> {
        self.in_project_file_access(
            access,
            |_, _| Ok(()),
            move |broker, access, records, _| {
                let now = broker.now();
                let record = access.current_record(broker, records)?;
                let Some((previous, replacement)) = replacement else {
                    return current_catalogue(record, id, now).map(|_| ());
                };
                if record.skill_catalogue.as_ref().map(|entry| entry.id) != previous
                    || now >= replacement.expires
                {
                    return Err(Error::NotFound);
                }
                reserve_catalogue(records, access, &replacement, now)?;
                access.current_record(broker, records)?.skill_catalogue = Some(replacement);
                Ok(())
            },
        )
        .await
    }
}

fn reserve_catalogue(
    records: &mut Records,
    access: &ProjectAccess,
    replacement: &Entry,
    now: u64,
) -> Result<()> {
    for record in records.operators.values_mut() {
        if record
            .skill_catalogue
            .as_ref()
            .is_some_and(|entry| now >= entry.expires)
        {
            record.skill_catalogue = None;
        }
    }
    let retained = records
        .operators
        .iter()
        .filter(|(id, _)| **id != access.check.id)
        .filter_map(|(_, record)| record.skill_catalogue.as_ref())
        .map(|entry| entry.catalogue.logical_bytes());
    check_capacity(replacement.catalogue.logical_bytes(), retained)
}

fn check_capacity(bytes: usize, retained: impl Iterator<Item = usize>) -> Result<()> {
    if bytes > limits::CATALOGUE_BYTES {
        return Err(Error::ResourceLimit);
    }
    let (count, bytes) = retained.fold((1, bytes), |(count, total), entry| {
        (count + 1, total + entry)
    });
    if count > limits::CATALOGUES || bytes > limits::RETAINED_BYTES {
        return Err(Error::Busy);
    }
    Ok(())
}

fn current_catalogue(record: &Record, id: Id, now: u64) -> Result<&Entry> {
    record
        .skill_catalogue
        .as_ref()
        .filter(|entry| entry.current(id, now))
        .ok_or(Error::NotFound)
}

fn new_id() -> Result<Id> {
    let id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
    Id::parse(&id.to_string()).map_err(|_| Error::Internal)
}

fn inspection_error(error: core::Error) -> Error {
    match error {
        core::Error::Limit => Error::ResourceLimit,
        _ => Error::Internal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_byte_and_count_budgets_are_independent() {
        assert_eq!(
            check_capacity(limits::CATALOGUE_BYTES + 1, std::iter::empty()),
            Err(Error::ResourceLimit)
        );
        assert_eq!(
            check_capacity(128, std::iter::repeat_n(128, limits::CATALOGUES - 1)),
            Ok(())
        );
        assert_eq!(
            check_capacity(128, std::iter::repeat_n(128, limits::CATALOGUES)),
            Err(Error::Busy)
        );
        let per = limits::CATALOGUE_BYTES;
        assert_eq!(check_capacity(per, [per, per, per].into_iter()), Ok(()));
        assert_eq!(
            check_capacity(per, [per, per, per, 1].into_iter()),
            Err(Error::Busy)
        );
    }
}
