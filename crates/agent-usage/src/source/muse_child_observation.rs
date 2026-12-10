//! Read model evidence from a verified Muse child; no caller-provided paths.
use super::codex_child_turn::safe_model;
use super::{Sources, provider_children::ProviderChildRef, provider_selected::verify_child};
use sodashitsu_persist::{Error, Kind, Result, Stage, file::Metadata, operation::Context};
use sodashitsu_protocol::agent_report::{ReportedEngine, SessionId};
const TAIL: u64 = 256 * 1024;
const MAX: u64 = 512 * 1024 * 1024;

#[derive(Clone)]
pub struct MuseChildObservation {
    pub model: Option<String>,
    pub child_session: String,
    proof: ProviderChildRef,
    child_seal: Metadata,
}
impl MuseChildObservation {
    /// Reuse only evidence whose complete child seal is present in the fresh parent page.
    pub fn matches_current_child(&self, proof: &ProviderChildRef) -> bool {
        self.proof.same_birth_binding(proof) && proof.child_metadata() == Some(self.child_seal)
    }
    /// Identity only; append is permitted. Full seal must be verified separately.
    pub fn same_child_identity(&self, other: &Self) -> bool {
        self.proof.same_birth_binding(&other.proof)
            && self.child_seal.identity == other.child_seal.identity
    }
}
fn model(bytes: &[u8], partial_head: bool, child: &str, birth_us: u64) -> Option<String> {
    let mut start = 0;
    if partial_head {
        start = bytes
            .iter()
            .position(|b| *b == b'\n')
            .map_or(bytes.len(), |i| i + 1);
    }
    let tail = &bytes[start..];
    let complete = tail.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    if tail[complete..]
        .windows(b"run.model.configured".len())
        .any(|w| w == b"run.model.configured")
    {
        return None;
    }
    for line in tail[..complete]
        .split(|b| *b == b'\n')
        .rev()
        .filter(|v| !v.is_empty())
    {
        let Some(row) = crate::parse_line(line) else {
            continue;
        };
        if row["stream"]["kind"] != "session"
            || row["stream"]["id"] != child
            || row["payload_type"] != "run.model.configured"
        {
            continue;
        }
        if row["schema_version"] != 1
            || row["payload_schema_version"] != 1
            || row["payload"]["kind"] != "run_model"
            || row["recorded_at"]
                .as_u64()
                .is_none_or(|v| v < birth_us || v > 9_007_199_254_740_991)
        {
            return None;
        }
        return row["payload"]["record"]["model_id"]
            .as_str()
            .filter(|s| safe_model(s))
            .map(str::to_owned);
    }
    None
}
impl Sources {
    pub fn muse_child_observation(
        &self,
        ctx: &Context,
        parent: &SessionId,
        proof: &ProviderChildRef,
    ) -> Result<Option<MuseChildObservation>> {
        if !proof.belongs_to(ReportedEngine::Muse, parent) {
            return Ok(None);
        }
        let (result, partial) = self.with_conversation_record(
            ctx,
            ReportedEngine::Muse,
            parent,
            MAX,
            |search, parent_record| {
                if parent_record.file.metadata() != proof.seal() {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                let value = self.muse_child(
                    ctx,
                    search,
                    &parent_record,
                    proof,
                    MAX,
                    true,
                    |search, child| {
                        if !verify_child(ctx, &child, proof)? {
                            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                        }
                        let metadata = child.file.metadata();
                        let start = metadata.len.saturating_sub(TAIL);
                        let Some(bytes) = search.window(
                            ctx,
                            &child.file,
                            start,
                            (metadata.len - start) as usize,
                        )?
                        else {
                            return Ok(None);
                        };
                        let value = model(&bytes, start > 0, proof.binding(), proof.birth());
                        if !child.still_named(ctx, search)? {
                            return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                        }
                        Ok(Some(MuseChildObservation {
                            model: value,
                            child_session: proof.binding().to_owned(),
                            proof: proof.clone(),
                            child_seal: metadata,
                        }))
                    },
                )?;
                if !parent_record.still_named(ctx, search)? {
                    return Err(Error::new(Kind::IdentityChanged, Stage::Read));
                }
                Ok(value)
            },
        )?;
        if partial {
            return Ok(None);
        }
        Ok(result.flatten())
    }
    pub fn verify_muse_child_observation(
        &self,
        ctx: &Context,
        parent: &SessionId,
        proof: &ProviderChildRef,
        observed: &MuseChildObservation,
    ) -> Result<bool> {
        if !proof.belongs_to(ReportedEngine::Muse, parent)
            || observed.proof != *proof
            || observed.child_session != proof.binding()
        {
            return Ok(false);
        }
        let (value, partial) = self.with_conversation_record(
            ctx,
            ReportedEngine::Muse,
            parent,
            MAX,
            |search, parent_record| {
                if parent_record.file.metadata() != proof.seal() {
                    return Ok(false);
                }
                let child = self
                    .muse_child(
                        ctx,
                        search,
                        &parent_record,
                        proof,
                        MAX,
                        true,
                        |search, child| {
                            if child.file.metadata() != observed.child_seal
                                || !verify_child(ctx, &child, proof)?
                                || !child.still_named(ctx, search)?
                            {
                                return Ok(Some(false));
                            }
                            Ok(Some(true))
                        },
                    )?
                    .unwrap_or(false);
                Ok(child && parent_record.still_named(ctx, search)?)
            },
        )?;
        Ok(!partial && value == Some(true))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn unknown_schema_of_latest_same_child_model_retires_old_value() {
        let row = |schema, id, value| {
            json!({"schema_version":schema,"payload_schema_version":1,"stream":{"kind":"session","id":id},"payload_type":"run.model.configured","recorded_at":1001,"payload":{"kind":"run_model","record":{"model_id":value}}}).to_string()+"\n"
        };
        let old = row(1, "child", "model-a");
        assert_eq!(
            model(
                (old.clone() + &row(2, "other", "private")).as_bytes(),
                false,
                "child",
                1000
            )
            .as_deref(),
            Some("model-a")
        );
        assert!(
            model(
                (old + &row(2, "child", "model-b")).as_bytes(),
                false,
                "child",
                1000
            )
            .is_none(),
            "unknown schema cannot revive the previous child model"
        );
    }
    #[test]
    fn newest_muse_model_only_and_no_tail_revival() {
        let row = |id: &str, at: u64, version: u64, model: &str| {
            json!({"schema_version":1,"payload_schema_version":version,"stream":{"kind":"session","id":id},"payload_type":"run.model.configured","recorded_at":at,"payload":{"kind":"run_model","record":{"model_id":model}}}).to_string()+"\n"
        };
        let old = row("child", 1000, 1, "model-a");
        let foreign = row("other", 2000, 1, "private");
        assert_eq!(
            model((old.clone() + &foreign).as_bytes(), false, "child", 1000).as_deref(),
            Some("model-a")
        );
        assert!(
            model(
                (old.clone() + &row("child", 1001, 2, "model-b")).as_bytes(),
                false,
                "child",
                1000
            )
            .is_none()
        );
        assert!(
            model(
                (old.clone() + "{\"payload_type\":\"run.model.configured\"").as_bytes(),
                false,
                "child",
                1000
            )
            .is_none()
        );
        assert!(model(old.as_bytes(), false, "child", 1001).is_none());
        assert!(
            model(
                (old.clone() + &row("child", 1002, 1, "bad model")).as_bytes(),
                false,
                "child",
                1000
            )
            .is_none()
        );
        assert_eq!(
            model(
                row("child", 1002, 1, "good:model[1m]").as_bytes(),
                false,
                "child",
                1000
            )
            .as_deref(),
            Some("good:model[1m]")
        );
    }
}
