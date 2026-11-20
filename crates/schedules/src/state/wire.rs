use super::*;
use crate::json_failure;
use serde::Deserializer;
use sodashitsu_protocol::json;
use std::{collections::HashSet, io::Write};

pub const MAX_DOCUMENT_BYTES: usize = json::MAX_INPUT_BYTES;
const SCHEMA_VERSION: u16 = 1;
const JSON_LIMITS: json::Limits = json::Limits {
    input_bytes: MAX_DOCUMENT_BYTES,
    output_bytes: MAX_DOCUMENT_BYTES,
    max_depth: 16,
    max_nodes: 16_384,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    schema_version: u16,
    revision: u64,
    jobs: Vec<Arc<Job>>,
    runs: Vec<Arc<Run>>,
}

#[derive(Serialize)]
struct View<'a> {
    schema_version: u16,
    revision: u64,
    jobs: Vec<&'a Job>,
    runs: &'a [Arc<Run>],
}

pub(super) fn nullable<'de, D, T>(decoder: D) -> std::result::Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(decoder)
}

#[derive(Default)]
struct Count(usize);

impl Write for Count {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self
            .0
            .checked_add(bytes.len())
            .ok_or_else(|| std::io::Error::other("schedule size overflow"))?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn encoded_size(value: &impl Serialize) -> Result<usize> {
    let mut count = Count::default();
    serde_json::to_writer(&mut count, value).map_err(|_| Error::Limit)?;
    Ok(count.0)
}

impl Document {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let value = json::parse(bytes, JSON_LIMITS).map_err(json_failure)?;
        if !value.is_object()
            || !value["jobs"]
                .as_array()
                .is_some_and(|rows| rows.iter().all(serde_json::Value::is_object))
            || !value["runs"].as_array().is_some_and(|rows| {
                rows.iter()
                    .all(|row| row.is_object() && row["state"].is_object())
            })
        {
            return Err(Error::Invalid);
        }
        let input: Wire = serde_json::from_value(value).map_err(|_| Error::Invalid)?;
        let doc = Self::from_wire(input)?;
        if doc.size_with_recovery()? > MAX_DOCUMENT_BYTES {
            return Err(Error::Limit);
        }
        Ok(doc)
    }

    pub fn to_json(&self) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec(&self.view()).map_err(|_| Error::Invalid)?;
        if bytes.len() > MAX_DOCUMENT_BYTES {
            return Err(Error::Limit);
        }
        Ok(bytes)
    }

    fn view(&self) -> View<'_> {
        View {
            schema_version: SCHEMA_VERSION,
            revision: self.revision,
            jobs: self.jobs().collect(),
            runs: &self.runs,
        }
    }

    fn from_wire(input: Wire) -> Result<Self> {
        if input.schema_version != SCHEMA_VERSION
            || input.revision == 0 && (!input.jobs.is_empty() || !input.runs.is_empty())
        {
            return Err(Error::Invalid);
        }
        if input.jobs.len() > JOB_LIMIT || input.runs.len() > RUN_LIMIT {
            return Err(Error::Limit);
        }
        let mut jobs = BTreeMap::new();
        for job in input.jobs {
            if job.draft.enabled() != job.next_ms.is_some()
                || job
                    .next_ms
                    .is_some_and(|time| job.draft.initial_time(time) != Some(time))
                || jobs.insert(job.id, job).is_some()
            {
                return Err(Error::Invalid);
            }
        }
        let mut all_job_ids: HashSet<_> = jobs.keys().copied().collect();
        all_job_ids.extend(input.runs.iter().map(|run| run.job_id));
        let mut run_ids = HashSet::new();
        let mut active = HashSet::new();
        for run in &input.runs {
            if all_job_ids.contains(&run.id) || !run_ids.insert(run.id) {
                return Err(Error::Invalid);
            }
            if !run.state.valid_for(run) || (run.running() && !active.insert(run.job_id)) {
                return Err(Error::Invalid);
            }
        }
        if active.len() > ACTIVE_LIMIT {
            return Err(Error::Limit);
        }
        Ok(Self {
            revision: input.revision,
            jobs,
            runs: input.runs,
        })
    }

    pub(super) fn fit_document(&mut self) -> Result<()> {
        let mut remaining = self
            .size_with_recovery()?
            .saturating_sub(MAX_DOCUMENT_BYTES);
        if remaining == 0 {
            return Ok(());
        }
        let mut evict = HashSet::new();
        for run in self.runs.iter().filter(|run| !run.running()) {
            evict.insert(run.id);
            let comma = usize::from(self.runs.len() > evict.len());
            remaining = remaining.saturating_sub(encoded_size(run)? + comma);
            if remaining == 0 {
                self.runs.retain(|run| !evict.contains(&run.id));
                return Ok(());
            }
        }
        Err(Error::Limit)
    }

    fn size_with_recovery(&self) -> Result<usize> {
        let digits = |number: u64| number.checked_ilog10().unwrap_or(0) as usize + 1;
        let max_time_digits = digits(UtcMillis::MAX);
        let mut extra = digits(u64::MAX) - digits(self.revision);
        for job in self.jobs() {
            if let (Trigger::Interval { .. }, Some(next)) = (job.draft.trigger(), job.next_ms) {
                // Recovery may grow both times, or write null and change true to false.
                extra += max_time_digits - digits(next.value());
                extra += max_time_digits - digits(job.updated_ms.value());
                extra += 1;
            }
        }
        let active = self.runs().filter(|run| run.running()).count();
        if active != 0 {
            let largest = RunState::recovered(UtcMillis::new(UtcMillis::MAX)?);
            extra += active * (encoded_size(&largest)? - encoded_size(&RunState::Running {})?);
        }
        encoded_size(&self.view())?
            .checked_add(extra)
            .ok_or(Error::Limit)
    }
}

impl RunState {
    fn valid_for(&self, run: &Run) -> bool {
        let Self::Finished {
            kind,
            at_ms,
            exit_code,
            output,
        } = self
        else {
            return true;
        };
        if *at_ms < run.started_ms || output.chars().count() > OUTPUT_CHARACTERS {
            return false;
        }
        match (kind, run.draft.action(), exit_code) {
            (ResultKind::Sent | ResultKind::Unknown, Action::Agent { .. }, None)
            | (ResultKind::Succeeded, Action::Command { .. }, Some(0))
            | (ResultKind::Interrupted | ResultKind::Failed, _, None) => true,
            (ResultKind::Failed, Action::Command { .. }, Some(code)) => *code != 0,
            _ => false,
        }
    }
}
