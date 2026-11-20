use super::project_read::{ProjectAccess, SCAN_FINAL_RESERVE};
use super::{Actor, Broker, Error, Record, Records, Result};
use sodashitsu_persist::operation::Context;
use sodashitsu_tasks::machine_operator::project_skill::{Inspection, Operation, Reply, Request};
use sodashitsu_work_inspection::{self as core, Catalogue, Expiry, Id, limits};
use sodashitsu_workspace_files::{self as files, ProjectSpec};
use std::{sync::Arc, time::Instant};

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

impl Broker {
    pub(in crate::runtime) async fn machine_operator_skill(
        self: &Arc<Self>,
        actor: &Actor,
        request: &Request,
    ) -> Result<Reply> {
        let access = self.skill_access(actor, request)?;
        let inspection = match &request.operation {
            Operation::List(kind) => {
                let kind = *kind;
                let cutoff = access.deadline - 2 * SCAN_FINAL_RESERVE;
                let catalogue = self
                    .observe_skill_project(&access, move |ctx, project| {
                        core::inspect_fixed(ctx, project, kind, cutoff)
                    })
                    .await?;
                let id = new_id()?;
                let workspace = Id::parse(&request.query.workspace_id.to_string())
                    .map_err(|_| Error::Internal)?;
                let listing = self
                    .in_project_file_access(
                        access,
                        |_, _| Ok(()),
                        move |broker, access, records, _| {
                            let (expiry, entry) =
                                catalogue_entry(broker, access, records, id, Arc::new(catalogue))?;
                            let listing = entry
                                .catalogue
                                .reply(id, workspace, expiry)
                                .map_err(inspection_error)?;
                            access.current_record(broker, records)?.skill_catalogue = Some(entry);
                            Ok(listing)
                        },
                    )
                    .await?;
                Inspection::Listed(listing)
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
                Inspection::Read(read)
            }
        };
        Ok(Reply::new(request.query, inspection))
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
    pub(in crate::runtime) async fn pause_encoded_skill_reply(&self) {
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

    pub(in crate::runtime) async fn confirm_operator_skill_reply(
        self: &Arc<Self>,
        actor: &Actor,
        request: &Request,
        id: Id,
        deadline: Instant,
    ) -> Result<()> {
        let mut access = self.skill_access(actor, request)?;
        access.deadline = access.deadline.min(deadline);
        self.in_project_file_access(
            access,
            |_, _| Ok(()),
            move |broker, access, records, _| {
                let now = broker.now();
                let record = access.current_record(broker, records)?;
                current_catalogue(record, id, now).map(|_| ())
            },
        )
        .await
    }
}

fn catalogue_entry(
    broker: &Broker,
    access: &ProjectAccess,
    records: &mut Records,
    id: Id,
    catalogue: Arc<Catalogue>,
) -> Result<(Expiry, Entry)> {
    let now = broker.now();
    let expires = access
        .current_record(broker, records)?
        .expires
        .min(now.saturating_add(limits::TTL_MS));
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
    check_capacity(catalogue.logical_bytes(), retained)?;
    let utc = broker
        .clock
        .utc_ms()
        .saturating_add(expires.saturating_sub(now));
    let expiry = Expiry::new(utc).map_err(|_| Error::Internal)?;
    Ok((
        expiry,
        Entry {
            id,
            expires,
            catalogue,
        },
    ))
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
