use crate::runtime::{Error, Result, storage::StateFiles};
use sodashitsu_schedules::{Document, UtcMillis};
use std::sync::Arc;
use tokio::sync::watch;

/// Only the scheduler owns this writer. Readers observe completed replacements.
pub(in crate::runtime) struct Store {
    files: Arc<StateFiles>,
    current: watch::Sender<Arc<Document>>,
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

    pub(super) fn snapshot(&self) -> Arc<Document> {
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
}

#[cfg(test)]
mod tests;
