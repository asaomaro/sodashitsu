//! Independent bounded, read-only model catalog for the serving machine.
mod claude;
pub(in crate::runtime) mod codex;
mod extra;
mod metadata;
#[cfg(test)]
mod tests;

use crate::runtime::agents::Failure;
use serde::Serialize;
use sodashitsu_persist::{
    Kind,
    operation::{OperationPool, Outcome},
};
#[cfg(test)]
use sodashitsu_protocol::agent_report::Engine;
use sodashitsu_protocol::agent_summary::RunnerKind;
use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_TIME: Duration = Duration::from_secs(10);

pub(in crate::runtime) fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(12)
}

#[derive(Clone)]
pub(in crate::runtime) struct Catalog {
    operations: OperationPool,
    extra_cache: std::sync::Arc<[tokio::sync::Mutex<Option<(Instant, Options)>>; 5]>,
    #[cfg(test)]
    fixture: std::sync::Arc<std::sync::Mutex<Option<(PathBuf, PathBuf)>>>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            operations: OperationPool::new(),
            extra_cache: std::sync::Arc::new(std::array::from_fn(|_| {
                tokio::sync::Mutex::new(None)
            })),
            #[cfg(test)]
            fixture: Default::default(),
        }
    }
}

#[derive(Clone, Serialize)]
pub(in crate::runtime) struct Options {
    kind: &'static str,
    source: &'static str,
    checked_at_ms: u64,
    models: Vec<metadata::Model>,
}

impl Catalog {
    pub(in crate::runtime) async fn read(
        &self,
        engine: impl Into<RunnerKind>,
    ) -> Result<Options, Failure> {
        self.read_refresh(engine.into(), false).await
    }

    pub(in crate::runtime) async fn read_refresh(
        &self,
        engine: RunnerKind,
        refresh: bool,
    ) -> Result<Options, Failure> {
        let index = match engine {
            RunnerKind::Muse => Some(0),
            RunnerKind::Agy => Some(1),
            RunnerKind::Copilot => Some(2),
            RunnerKind::Grok => Some(3),
            RunnerKind::Cursor => Some(4),
            _ => None,
        };
        if let Some(index) = index {
            let started = Instant::now();
            let catalog = self.clone();
            return tokio::spawn(async move {
                let mut cache = catalog.extra_cache[index].lock().await;
                if let Some((at, options)) = cache.as_ref() {
                    let ttl = if options.models.is_empty() {
                        Duration::from_secs(5)
                    } else {
                        Duration::from_secs(300)
                    };
                    if at.elapsed() < ttl && (!refresh || *at >= started) {
                        return Ok(options.clone());
                    }
                }
                let options = catalog.read_uncached(engine).await?;
                *cache = Some((Instant::now(), options.clone()));
                Ok(options)
            })
            .await
            .map_err(|_| Failure::Internal)?;
        }
        self.read_uncached(engine).await
    }

    async fn read_uncached(&self, engine: RunnerKind) -> Result<Options, Failure> {
        let (claude_executable, codex_home) = self.locations();
        let operation = self
            .operations
            .start(MAX_TIME, move |context| {
                let mut source = "unavailable";
                let mut rows = None;
                match engine {
                    RunnerKind::Claude => {
                        rows = claude::read(context, &claude_executable);
                        if rows.as_ref().is_some_and(|rows| !rows.is_empty()) {
                            source = "cli";
                        }
                    }
                    RunnerKind::Codex => {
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
                    RunnerKind::Muse | RunnerKind::Agy | RunnerKind::Grok | RunnerKind::Cursor => {
                        rows = extra::read(context, engine);
                        if rows.as_ref().is_some_and(|rows| !rows.is_empty()) {
                            source = "cli";
                        }
                    }
                    RunnerKind::Copilot => {
                        // Fixed TypeScript reference catalog, not a live account query.
                        rows = Some(
                            [
                                "claude-sonnet-4.5",
                                "claude-sonnet-4",
                                "claude-haiku-4.5",
                                "gpt-5",
                                "gpt-5.1",
                                "gpt-5.1-codex-mini",
                                "gpt-5.1-codex",
                                "gemini-3-pro-preview",
                            ]
                            .into_iter()
                            .filter_map(|id| metadata::candidate(engine, id, id, &[]))
                            .collect(),
                        );
                        source = "reference";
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
            Outcome::TimedOut(cancellation) => {
                if engine.core().is_none() {
                    cancellation.settled().await;
                }
                Ok(Options::new(engine, "unavailable", Vec::new()))
            }
            Outcome::Cancelled(cancellation) => {
                if engine.core().is_none() {
                    cancellation.settled().await;
                }
                Err(Failure::Cancelled)
            }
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
    fn new(engine: RunnerKind, source: &'static str, models: Vec<metadata::Model>) -> Self {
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
