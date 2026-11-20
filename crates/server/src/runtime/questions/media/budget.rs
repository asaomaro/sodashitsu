use super::{Error, Result};
use std::sync::Arc;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

pub(super) use sodashitsu_protocol::pane_question::MEDIA_FILE_BYTES as FILE_BYTES;
pub(super) const TEXT_BYTES: usize = 2 * 1024 * 1024;
const QUESTION_BYTES: usize = 24 * 1024 * 1024;
const SERVER_BYTES: usize = 128 * 1024 * 1024;

#[derive(Clone)]
pub(super) struct ServerBudget(Arc<Semaphore>);

impl Default for ServerBudget {
    fn default() -> Self {
        Self(Arc::new(Semaphore::new(SERVER_BYTES)))
    }
}

impl ServerBudget {
    #[cfg(test)]
    pub(super) fn available(&self) -> usize {
        self.0.available_permits()
    }

    pub(super) fn question(&self) -> QuestionBudget {
        QuestionBudget {
            global: self.0.clone(),
            local: Arc::new(Semaphore::new(QUESTION_BYTES)),
        }
    }
}

#[derive(Clone)]
pub(super) struct QuestionBudget {
    global: Arc<Semaphore>,
    local: Arc<Semaphore>,
}

impl QuestionBudget {
    pub(super) fn reserve(&self) -> Reservation {
        Reservation {
            budget: self.clone(),
            permits: None,
            held: 0,
        }
    }
}

pub(super) struct Reservation {
    budget: QuestionBudget,
    permits: Option<Permits>,
    held: usize,
}

struct Permits {
    local: OwnedSemaphorePermit,
    global: OwnedSemaphorePermit,
}

impl Reservation {
    // Charge once for bytes that are owned by a worker or a published medium.
    pub(super) fn grow(&mut self, size: usize, limit: usize) -> Result<()> {
        if size > limit {
            return Err(Error::InvalidInput);
        }
        if size <= self.held {
            return Ok(());
        }
        let delta = u32::try_from(size - self.held).map_err(|_| Error::InvalidInput)?;
        let local = self
            .budget
            .local
            .clone()
            .try_acquire_many_owned(delta)
            .map_err(|_| Error::InvalidInput)?;
        let global = self
            .budget
            .global
            .clone()
            .try_acquire_many_owned(delta)
            .map_err(|_| Error::Busy)?;
        if let Some(permits) = self.permits.as_mut() {
            permits.local.merge(local);
            permits.global.merge(global);
        } else {
            self.permits = Some(Permits { local, global });
        }
        self.held = size;
        Ok(())
    }

    pub(super) fn shrink(&mut self, size: usize) {
        if size < self.held
            && let Some(permits) = self.permits.as_mut()
        {
            let delta = self.held - size;
            drop(permits.local.split(delta));
            drop(permits.global.split(delta));
            self.held = size;
        }
    }
}
