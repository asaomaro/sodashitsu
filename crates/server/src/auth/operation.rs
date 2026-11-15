use super::{Error, Reply, Result};
use tokio::{
    sync::oneshot,
    time::{Instant, timeout_at},
};
pub struct Operation {
    pub(crate) receiver: oneshot::Receiver<Result<Reply>>,
    pub(crate) complete: bool,
}
impl Operation {
    pub async fn wait(&mut self) -> Result<Reply> {
        if self.complete {
            return Err(Error::AlreadyCompleted);
        }
        let result = (&mut self.receiver).await.map_err(|_| Error::Closed);
        self.complete = true;
        result?
    }
    /// None means still pending; the same operation remains usable after timeout.
    pub async fn wait_until(&mut self, deadline: Instant) -> Result<Option<Reply>> {
        match timeout_at(deadline, self.wait()).await {
            Ok(result) => result.map(Some),
            Err(_) => Ok(None),
        }
    }
}
impl std::fmt::Debug for Operation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Operation")
            .field("complete", &self.complete)
            .finish()
    }
}
