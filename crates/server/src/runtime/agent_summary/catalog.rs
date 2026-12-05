//! Independent bounded, read-only model catalog for the serving machine.
mod claude;
pub(in crate::runtime) mod codex;
mod metadata;
#[cfg(test)]
mod tests;

use crate::runtime::agents::Failure;
use serde::Serialize;
use sodashitsu_persist::{
    Kind,
    operation::{OperationPool, Outcome},
};
use sodashitsu_protocol::agent_report::Engine;
use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_TIME: Duration = Duration::from_secs(10);

pub(in crate::runtime) fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(12)
}

#[derive(Default)]
pub(in crate::runtime) struct Catalog {
    operations: OperationPool,
    #[cfg(test)]
    fixture: std::sync::Mutex<Option<(PathBuf, PathBuf)>>,
}

#[derive(Serialize)]
pub(in crate::runtime) struct Options {
    kind: &'static str,
    source: &'static str,
    checked_at_ms: u64,
    models: Vec<metadata::Model>,
}

impl Catalog {
    pub(in crate::runtime) async fn read(&self, engine: Engine) -> Result<Options, Failure> {
        let (claude_executable, codex_home) = self.locations();
        let operation = self
            .operations
            .start(MAX_TIME, move |context| {
                let mut source = "unavailable";
                let mut rows = None;
                match engine {
                    Engine::Claude => {
                        rows = claude::read(context, &claude_executable);
                        if rows.as_ref().is_some_and(|rows| !rows.is_empty()) {
                            source = "cli";
                        }
                    }
                    Engine::Codex => {
                        if let Some(local) = codex_home
                            .as_deref()
                            .and_then(|home| codex::Local::open(context, home))
                        {
                            rows = local.live();
                            if rows.is_some() {
                                source = "cli";
                            } else {
                                rows = local.cache();
                                if rows.is_some() {
                                    source = "local-cache";
                                }
                            }
                        }
                    }
                }
                Ok(Options::new(engine, source, rows.unwrap_or_default()))
            })
            .map_err(|error| {
                if error.kind == Kind::PoolFull {
                    Failure::Busy
                } else {
                    Failure::Internal
                }
            })?;
        match operation.wait().await {
            Outcome::Finished(Ok(options)) => Ok(options),
            Outcome::TimedOut(_) => Ok(Options::new(engine, "unavailable", Vec::new())),
            Outcome::Cancelled(_) => Err(Failure::Cancelled),
            _ => Err(Failure::Internal),
        }
    }

    fn locations(&self) -> (PathBuf, Option<PathBuf>) {
        #[cfg(test)]
        if let Some((claude, home)) = self.fixture.lock().unwrap().as_ref() {
            return (claude.clone(), Some(home.clone()));
        }
        let home = std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".codex")));
        (PathBuf::from("claude"), home)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn set_fixture(&self, claude: PathBuf, home: PathBuf) {
        *self.fixture.lock().unwrap() = Some((claude, home));
    }
}

impl Options {
    fn new(engine: Engine, source: &'static str, models: Vec<metadata::Model>) -> Self {
        Self {
            kind: engine.as_str(),
            source,
            checked_at_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
                .try_into()
                .unwrap_or(u64::MAX),
            models,
        }
    }
}
