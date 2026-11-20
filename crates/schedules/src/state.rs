use super::{Action, Draft, Error, Id, Result, Trigger, UtcMillis, bound_text_capacity};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};
mod wire;
pub use wire::MAX_DOCUMENT_BYTES;

const JOB_LIMIT: usize = 128;
const RUN_LIMIT: usize = 500;
pub const ACTIVE_LIMIT: usize = 4;
const OUTPUT_CHARACTERS: usize = 8192;
const RECOVERY_OUTPUT: &str = "サーバーの終了により中断されました";

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    id: Id,
    draft: Arc<Draft>,
    #[serde(deserialize_with = "wire::nullable")]
    next_ms: Option<UtcMillis>,
    updated_ms: UtcMillis,
}

impl Job {
    pub fn id(&self) -> Id {
        self.id
    }

    pub fn draft(&self) -> &Draft {
        &self.draft
    }

    pub fn next_ms(&self) -> Option<UtcMillis> {
        self.next_ms
    }

    pub fn updated_ms(&self) -> UtcMillis {
        self.updated_ms
    }

    fn due(&self, now: UtcMillis) -> bool {
        self.draft.enabled() && self.next_ms.is_some_and(|due| due <= now)
    }

    fn set_next(&mut self, next: Option<UtcMillis>) {
        self.next_ms = next;
        if next.is_none() && self.draft.enabled() {
            Arc::make_mut(&mut self.draft).disable();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartMode {
    Scheduled,
    Manual,
}

pub enum Completion {
    AgentSent { output: String },
    AgentUnknown { output: String },
    CommandExited { code: i32, output: String },
    Failed { output: String },
    Interrupted { output: String },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ResultKind {
    Sent,
    Unknown,
    Succeeded,
    Failed,
    Interrupted,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "phase", rename_all = "snake_case", deny_unknown_fields)]
pub enum RunState {
    Running {},
    Finished {
        kind: ResultKind,
        at_ms: UtcMillis,
        #[serde(deserialize_with = "wire::nullable")]
        exit_code: Option<i32>,
        output: String,
    },
}

impl RunState {
    fn from_completion(completion: Completion, action: &Action, at_ms: UtcMillis) -> Result<Self> {
        let (kind, exit_code, mut output) = match (completion, action) {
            (Completion::AgentSent { output }, Action::Agent { .. }) => {
                (ResultKind::Sent, None, output)
            }
            (Completion::AgentUnknown { output }, Action::Agent { .. }) => {
                (ResultKind::Unknown, None, output)
            }
            (Completion::CommandExited { code, output }, Action::Command { .. }) => {
                let kind = if code == 0 {
                    ResultKind::Succeeded
                } else {
                    ResultKind::Failed
                };
                (kind, Some(code), output)
            }
            (Completion::Failed { output }, _) => (ResultKind::Failed, None, output),
            (Completion::Interrupted { output }, _) => (ResultKind::Interrupted, None, output),
            _ => return Err(Error::Invalid),
        };
        if let Some((end, _)) = output.char_indices().nth(OUTPUT_CHARACTERS) {
            output.truncate(end);
        }
        bound_text_capacity(&mut output, OUTPUT_CHARACTERS * 4);
        Ok(Self::Finished {
            kind,
            at_ms,
            exit_code,
            output,
        })
    }

    fn recovered(at_ms: UtcMillis) -> Self {
        Self::Finished {
            kind: ResultKind::Interrupted,
            at_ms,
            exit_code: None,
            output: RECOVERY_OUTPUT.into(),
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    id: Id,
    job_id: Id,
    draft: Arc<Draft>,
    started_ms: UtcMillis,
    state: RunState,
}

impl Run {
    pub fn id(&self) -> Id {
        self.id
    }

    pub fn job_id(&self) -> Id {
        self.job_id
    }

    pub fn draft(&self) -> &Draft {
        &self.draft
    }

    pub fn started_ms(&self) -> UtcMillis {
        self.started_ms
    }

    pub fn state(&self) -> &RunState {
        &self.state
    }

    fn running(&self) -> bool {
        matches!(self.state, RunState::Running {})
    }
}

pub struct Started {
    document: Document,
    run: Arc<Run>,
}

impl Started {
    pub fn into_parts(self) -> (Document, Arc<Run>) {
        (self.document, self.run)
    }
}

#[derive(Clone, Default)]
pub struct Document {
    revision: u64,
    jobs: BTreeMap<Id, Arc<Job>>,
    runs: Vec<Arc<Run>>,
}

impl Document {
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn jobs(&self) -> impl ExactSizeIterator<Item = &Job> {
        self.jobs.values().map(Arc::as_ref)
    }

    pub fn runs(&self) -> impl DoubleEndedIterator<Item = &Run> + ExactSizeIterator {
        self.runs.iter().map(Arc::as_ref)
    }

    pub fn job(&self, id: Id) -> Option<&Job> {
        self.jobs.get(&id).map(Arc::as_ref)
    }

    pub fn due(&self, now: UtcMillis) -> Vec<Id> {
        let mut due = self
            .jobs
            .values()
            .filter(|job| job.due(now))
            .filter_map(|job| job.next_ms.map(|when| (when, job.id)))
            .collect::<Vec<_>>();
        due.sort_unstable();
        due.into_iter().map(|(_, id)| id).collect()
    }

    pub fn insert(&self, id: Id, draft: Draft, now: UtcMillis) -> Result<Self> {
        if self.contains_id(id) {
            return Err(Error::Conflict);
        }
        if self.jobs.len() >= JOB_LIMIT {
            return Err(Error::Limit);
        }
        self.save_job(id, draft, now, None)
    }

    pub fn update(&self, id: Id, draft: Draft, now: UtcMillis) -> Result<Self> {
        let before = self.job(id).ok_or(Error::NotFound)?;
        self.save_job(id, draft, now, Some(before))
    }

    fn save_job(&self, id: Id, draft: Draft, now: UtcMillis, before: Option<&Job>) -> Result<Self> {
        let next_ms = match before {
            Some(before)
                if before.draft.enabled() == draft.enabled()
                    && before.draft.trigger() == draft.trigger() =>
            {
                before.next_ms
            }
            _ => draft.initial_time(now),
        };
        let mut job = Job {
            id,
            draft: Arc::new(draft),
            next_ms: None,
            updated_ms: now,
        };
        job.set_next(next_ms);
        let mut next = self.change()?;
        next.jobs.insert(id, Arc::new(job));
        next.fit_document()?;
        Ok(next)
    }

    pub fn remove(&self, id: Id) -> Result<Self> {
        if self.job(id).is_none() {
            return Err(Error::NotFound);
        }
        let mut next = self.change()?;
        next.jobs.remove(&id);
        Ok(next)
    }

    pub fn start(
        &self,
        job_id: Id,
        run_id: Id,
        mode: StartMode,
        now: UtcMillis,
    ) -> Result<Option<Started>> {
        let job = self.job(job_id).ok_or(Error::NotFound)?;
        if mode == StartMode::Scheduled && !job.due(now) {
            return Ok(None);
        }
        if self.contains_id(run_id) {
            return Err(Error::Conflict);
        }
        let running = self.runs.iter().filter(|run| run.running());
        if running.clone().any(|run| run.job_id == job_id) || running.count() >= ACTIVE_LIMIT {
            return Err(Error::Busy);
        }
        let run = Arc::new(Run {
            id: run_id,
            job_id,
            draft: job.draft.clone(),
            started_ms: now,
            state: RunState::Running {},
        });
        let mut document = self.change()?;
        if mode == StartMode::Scheduled {
            let mut next_job = job.clone();
            next_job.set_next(job.draft.following_time(now));
            next_job.updated_ms = now;
            document.jobs.insert(job_id, Arc::new(next_job));
        }
        document.runs.push(run.clone());
        if document.runs.len() > RUN_LIMIT {
            document.evict_oldest_finished()?;
        }
        document.fit_document()?;
        Ok(Some(Started { document, run }))
    }

    pub fn finish(&self, id: Id, completion: Completion, now: UtcMillis) -> Result<Self> {
        let position = self
            .runs
            .iter()
            .position(|run| run.id == id)
            .ok_or(Error::NotFound)?;
        let previous = self.runs[position].as_ref();
        if !previous.running() {
            return Err(Error::Conflict);
        }
        let state = RunState::from_completion(
            completion,
            previous.draft.action(),
            now.max(previous.started_ms),
        )?;
        let mut next = self.change()?;
        let mut run = previous.clone();
        run.state = state;
        next.runs[position] = Arc::new(run);
        next.fit_document()?;
        Ok(next)
    }

    pub fn recover(&self, now: UtcMillis) -> Result<Self> {
        let overdue_interval = |job: &Job| {
            matches!(job.draft.trigger(), Trigger::Interval { .. })
                && job.next_ms.is_some_and(|next| next < now)
        };
        if !self.jobs().any(overdue_interval) && !self.runs().any(Run::running) {
            return Ok(self.clone());
        }
        let mut next = self.change()?;
        for entry in next.jobs.values_mut().filter(|job| overdue_interval(job)) {
            let job = Arc::make_mut(entry);
            job.set_next(job.draft.initial_time(now));
            job.updated_ms = now.max(job.updated_ms);
        }
        for entry in next.runs.iter_mut().filter(|run| run.running()) {
            let run = Arc::make_mut(entry);
            run.state = RunState::recovered(now.max(run.started_ms));
        }
        next.fit_document()?;
        Ok(next)
    }

    fn contains_id(&self, id: Id) -> bool {
        self.jobs.contains_key(&id) || self.runs.iter().any(|run| run.id == id || run.job_id == id)
    }

    fn change(&self) -> Result<Self> {
        let revision = self.revision.checked_add(1).ok_or(Error::Limit)?;
        Ok(Self {
            revision,
            ..self.clone()
        })
    }

    fn evict_oldest_finished(&mut self) -> Result<()> {
        let index = self
            .runs
            .iter()
            .position(|run| !run.running())
            .ok_or(Error::Limit)?;
        self.runs.remove(index);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
