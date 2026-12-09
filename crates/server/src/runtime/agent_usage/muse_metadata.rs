//! Live-only Muse metadata. Cached values are rechecked against current seals.
use sodashitsu_agent_usage::{MuseChildObservation, ProviderChildRef, ProviderParentPage, Sources};
use sodashitsu_persist::{Result, operation::Context};
use sodashitsu_protocol::agent_report::SessionId;
use std::{
    ffi::OsStr,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use uuid::Uuid;
const TTL: Duration = Duration::from_secs(30);
const MAX: usize = 64;
static CACHE: OnceLock<Mutex<Vec<Entry>>> = OnceLock::new();
static VIEW: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
#[derive(Clone)]
struct Entry {
    owner: Uuid,
    id: String,
    proof: ProviderChildRef,
    observed: MuseChildObservation,
    effort: Option<&'static str>,
    viewed: Option<Instant>,
}
pub(super) struct Collected {
    values: Vec<(String, Option<String>, Option<&'static str>)>,
    updates: Vec<Entry>,
    pub next: usize,
}
impl Collected {
    pub(super) fn apply(&self, agents: &mut [serde_json::Value]) {
        for (id, model, effort) in &self.values {
            if let Some(agent) = agents
                .iter_mut()
                .find(|row| row["agent_id"].as_str() == Some(id))
            {
                if let Some(model) = model {
                    agent["model"] = model.clone().into();
                    agent["model_basis"] = "turn".into();
                }
                if let Some(effort) = effort {
                    agent["reasoning_effort"] = (*effort).into();
                    agent["reasoning_effort_basis"] = "session".into();
                }
            }
        }
    }
    pub(super) fn commit(self) {
        let Ok(mut cache) = CACHE.get_or_init(|| Mutex::new(Vec::new())).lock() else {
            return;
        };
        for entry in self.updates {
            cache.retain(|v| !(v.owner == entry.owner && v.id == entry.id));
            if cache.len() >= MAX {
                cache.remove(0);
            }
            cache.push(entry);
        }
    }
}
// Select a fixed group in cursor order, then give the least-recently viewed
// member the first chance at the single physical MSP slot. Missing evidence
// sorts before any timestamp; ties preserve the original order.
fn view_order(
    count: usize,
    cursor: usize,
    mut viewed: impl FnMut(usize) -> Option<Instant>,
) -> (Vec<usize>, usize) {
    if count == 0 {
        return (Vec::new(), 0);
    }
    let start = cursor % count;
    let mut indices: Vec<_> = (0..count.min(4)).map(|i| (start + i) % count).collect();
    let next = (start + indices.len()) % count;
    indices.sort_by_key(|index| viewed(*index));
    (indices, next)
}

pub(super) fn collect(
    ctx: &Context,
    sources: &Sources,
    parent: &SessionId,
    page: &ProviderParentPage,
    owner: Uuid,
    cursor: usize,
    search: &OsStr,
) -> Result<Collected> {
    let previous = CACHE
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    let mut values = Vec::new();
    let mut updates = Vec::new();
    // Never reuse an older observation without its parent/child seal check.
    for child in &page.items {
        let Some(proof) = child.proof.as_ref() else {
            continue;
        };
        let Some(old) = previous
            .iter()
            .find(|e| e.owner == owner && e.id == child.id && e.proof.same_birth_binding(proof))
        else {
            continue;
        };
        let model = old
            .observed
            .matches_current_child(proof)
            .then(|| old.observed.model.clone())
            .flatten();
        let effort = old.viewed.filter(|at| at.elapsed() < TTL).and(old.effort);
        if model.is_some() || effort.is_some() {
            values.push((child.id.clone(), model, effort));
        }
    }
    let (indices, next) = view_order(page.items.len(), cursor, |index| {
        let child = &page.items[index];
        let proof = child.proof.as_ref()?;
        previous
            .iter()
            .find(|entry| {
                entry.owner == owner
                    && entry.id == child.id
                    && entry.proof.same_birth_binding(proof)
            })
            .and_then(|entry| entry.viewed)
    });
    let mut did_view = false;
    for index in indices {
        ctx.ensure_live()?;
        let child = &page.items[index];
        let Some(proof) = child.proof.as_ref() else {
            continue;
        };
        let Some(observed) = sources.muse_child_observation(ctx, parent, proof)? else {
            continue;
        };
        let old = previous.iter().find(|e| {
            e.owner == owner
                && e.id == child.id
                && e.proof.same_birth_binding(proof)
                && e.observed.same_child_identity(&observed)
        });
        let mut viewed = old.and_then(|v| v.viewed);
        let mut effort = old.and_then(|v| viewed.filter(|at| at.elapsed() < TTL).and(v.effort));
        if viewed.is_none_or(|at| at.elapsed() >= TTL) && !did_view {
            if let (Ok(_permit), Some(home)) = (VIEW.try_acquire(), sources.muse_data_home()) {
                did_view = true;
                effort = crate::runtime::muse_msp::view_child_effort(
                    ctx,
                    search,
                    home,
                    &observed.child_session,
                );
                viewed = Some(Instant::now());
            }
        }
        if !sources.verify_muse_child_observation(ctx, parent, proof, &observed)? {
            values.retain(|(id, _, _)| id != &child.id);
            continue;
        }
        values.retain(|(id, _, _)| id != &child.id);
        values.push((child.id.clone(), observed.model.clone(), effort));
        updates.push(Entry {
            owner,
            id: child.id.clone(),
            proof: proof.clone(),
            observed,
            effort,
            viewed,
        });
    }
    Ok(Collected {
        values,
        updates,
        next,
    })
}

#[cfg(test)]
mod fairness_tests {
    use super::*;
    #[test]
    fn all_64_children_get_a_view_even_when_groups_recur_after_ttl() {
        let base = Instant::now();
        let mut last = [None; 64];
        let mut cursor = 0;
        // 2-second polls, 16 groups: each group recurs after 32 seconds,
        // so every previous view has expired by the time it is revisited.
        for tick in 0..64 {
            let now = base + Duration::from_secs(tick * 2);
            let (indices, next) = view_order(64, cursor, |index| last[index]);
            let candidate = indices
                .into_iter()
                .find(|index| last[*index].is_none_or(|at| now.duration_since(at) >= TTL))
                .unwrap();
            last[candidate] = Some(now);
            cursor = next;
        }
        assert!(last.iter().all(Option::is_some));
        assert_eq!(cursor, 0);
    }
}
