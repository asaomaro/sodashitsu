//! Bounded Grok ledger reads with one physical claim per selected session.
use super::{Search, Sources, grok_cursor};
use sodashitsu_persist::{Error, Kind, Result, Stage, operation::Context};
use sodashitsu_protocol::{
    agent_report::{GrokSessionId, ReportedEngine, SessionId},
    agent_usage::{Reading, State},
};
use std::{collections::BTreeSet, sync::Mutex};
const MAX: u64 = 2 * 1024 * 1024;
#[derive(Default)]
pub(super) struct Cache(Mutex<BTreeSet<String>>);
pub(super) struct Claim<'a> {
    cache: &'a Cache,
    id: String,
}
impl Cache {
    pub(super) fn claim(&self, id: &str) -> Result<Claim<'_>> {
        let mut held = self
            .0
            .lock()
            .map_err(|_| Error::new(Kind::WorkerLost, Stage::Read))?;
        if held.len() >= 64 || !held.insert(id.to_owned()) {
            return Err(Error::new(Kind::PoolFull, Stage::Read));
        }
        Ok(Claim {
            cache: self,
            id: id.to_owned(),
        })
    }
}
impl Drop for Claim<'_> {
    fn drop(&mut self) {
        if let Ok(mut held) = self.cache.0.lock() {
            held.remove(&self.id);
        }
    }
}
impl Sources {
    pub fn read_grok(&self, context: &Context, session: &SessionId) -> Result<Reading> {
        context.ensure_live()?;
        GrokSessionId::parse(session.as_str())
            .ok_or_else(|| Error::new(Kind::InvalidLimit, Stage::Read))?;
        let _claim = self.grok_usage.claim(session.as_str())?;
        let mut search = Search::default();
        let selected = grok_cursor::visit_leaf(
            context,
            &mut search,
            self.grok.as_deref(),
            ReportedEngine::Grok,
            session,
            MAX,
            grok_cursor::Leaf::GrokUsage,
            |search, record| {
                let size = record.file.metadata().len as usize;
                let bytes = record.file.read_window_stable(context, 0, size)?;
                let result = crate::grok::parse_grok(&bytes, session);
                if !record.still_named(context, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                Ok(result)
            },
        )?;
        context.ensure_live()?;
        if search.partial || search.changed {
            return Ok(Reading {
                state: State::Unavailable,
                partial: true,
            });
        }
        Ok(selected.unwrap_or(Reading {
            state: State::NotRecorded,
            partial: false,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::tests::{Temporary, run};
    use serde_json::json;
    use std::fs;
    #[tokio::test]
    async fn ledger_without_transcript_is_accepted_but_duplicate_parent_is_not() {
        let home = Temporary::new();
        let id = "12345678-1234-4234-8234-123456789abc";
        let root = home.0.join(".grok/sessions");
        let dir = root.join("one").join(id);
        fs::create_dir_all(&dir).unwrap();
        let row = json!({"sessionId":id,"updatedAt":"2026-12-01T00:00:00Z","session":{"inputTokens":10,"outputTokens":2,"cachedReadTokens":1,"cacheCreationTokens":1,"reasoningTokens":0,"totalTokens":12,"modelCalls":1}});
        fs::write(dir.join("usage.json"), row.to_string()).unwrap();
        let sources = Sources::new(Some(home.0.clone()), None, None);
        let session = ReportedEngine::Grok.parse_session(id).unwrap();
        run(move |context| {
            assert!(matches!(
                sources.read_grok(context, &session)?.state,
                State::Grok { usage: Some(_) }
            ));
            fs::create_dir_all(root.join("two").join(id)).unwrap();
            assert!(!matches!(
                sources.read_grok(context, &session)?.state,
                State::Grok { usage: Some(_) }
            ));
            Ok(())
        })
        .await;
    }
}
