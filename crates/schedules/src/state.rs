use super::{Action, Draft, Error, Id, Result, UtcMillis};
use std::{collections::BTreeMap, sync::Arc};

const JOB_LIMIT: usize = 128;
const RUN_LIMIT: usize = 500;
const ACTIVE_LIMIT: usize = 4;
const OUTPUT_CHARACTERS: usize = 8192;

#[derive(Clone)]
pub struct Job {
    id: Id,
    draft: Arc<Draft>,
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
    CommandExited { code: i32, output: String },
    Failed { output: String },
    Interrupted { output: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultKind {
    Sent,
    Succeeded,
    Failed,
    Interrupted,
}

#[derive(Clone, PartialEq, Eq)]
pub enum RunState {
    Running,
    Finished {
        kind: ResultKind,
        at_ms: UtcMillis,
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
        Ok(Self::Finished {
            kind,
            at_ms,
            exit_code,
            output,
        })
    }
}

#[derive(Clone)]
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
        matches!(self.state, RunState::Running)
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
            state: RunState::Running,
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
