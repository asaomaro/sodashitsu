use crate::runtime::{Error, Result, storage::StateFiles};
use sodashitsu_schedules::{Action, Document, Id, Run, Started, UtcMillis};
use std::sync::Arc;
use tokio::sync::watch;

/// Only the scheduler owns this writer. Readers observe completed replacements.
pub(in crate::runtime) struct Store {
    files: Arc<StateFiles>,
    current: watch::Sender<Arc<Document>>,
}

/// Created only after the allocation of this exact agent run is saved.
pub(in crate::runtime) struct CommittedAgent {
    run: Arc<Run>,
    pane: Id,
}

impl CommittedAgent {
    pub(super) fn job_id(&self) -> Id {
        self.run.job_id()
    }

    pub(super) fn id(&self) -> Id {
        self.run.id()
    }

    pub(in crate::runtime) fn pane(&self) -> Id {
        self.pane
    }

    pub(in crate::runtime) fn text(&self) -> &str {
        self.run.draft().action().input()
    }
}

impl Store {
    pub(in crate::runtime) async fn load(files: Arc<StateFiles>, now: UtcMillis) -> Result<Self> {
        let saved = files.load_schedules().await?;
        let document = Arc::new(saved.recover(now).map_err(|_| Error::InvalidState)?);
        if document.revision() != saved.revision() {
            files.save_schedules(document.clone()).await?;
        }
        let (current, _) = watch::channel(document);
        Ok(Self { files, current })
    }

    pub(in crate::runtime) fn snapshot(&self) -> Arc<Document> {
        self.current.borrow().clone()
    }

    pub(super) fn subscribe(&self) -> watch::Receiver<Arc<Document>> {
        self.current.subscribe()
    }

    pub(super) async fn publish(&mut self, document: Document) -> Result<()> {
        let document = Arc::new(document);
        self.files.save_schedules(document.clone()).await?;
        self.current.send_replace(document);
        Ok(())
    }

    pub(in crate::runtime) async fn publish_agent(
        &mut self,
        started: Started,
    ) -> Result<CommittedAgent> {
        let (document, run) = started.into_parts();
        let Action::Agent { pane_id, .. } = run.draft().action() else {
            return Err(Error::InvalidInput);
        };
        let pane = *pane_id;
        self.publish(document).await?;
        Ok(CommittedAgent { run, pane })
    }
}

#[cfg(test)]
mod tests;
