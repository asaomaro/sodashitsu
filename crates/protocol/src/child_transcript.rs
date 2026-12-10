//! Strict per-connection child transcript selection requests and bounded pages.
use crate::{agent_conversation::Cursor, pane_invocation::parse_id, subagent_report::Id};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

pub const MAX_SELECTIONS: usize = 64;
pub const FRAME_BYTES: usize = 1024 * 1024;
pub const MAX_ENTRIES: usize = 200;
pub const TEXT_UNITS: usize = 4000;

pub struct Open {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub agent_id: Id,
    pub report_revision: Uuid,
    pub birth_witness: Option<String>,
}
impl Open {
    pub fn parse(value: Value) -> Option<Self> {
        let fields = value.as_object()?;
        if !(5..=6).contains(&fields.len())
            || fields.keys().any(|key| {
                !matches!(
                    key.as_str(),
                    "workspace_id"
                        | "pane_id"
                        | "run_id"
                        | "agent_id"
                        | "report_revision"
                        | "birth_witness"
                )
            })
        {
            return None;
        }
        let uuid = |name: &str| parse_id(fields.get(name)?.as_str()?);
        let result = Self {
            workspace_id: uuid("workspace_id")?,
            pane_id: uuid("pane_id")?,
            run_id: uuid("run_id")?,
            agent_id: Id::parse_child(fields.get("agent_id")?.as_str()?)?,
            report_revision: uuid("report_revision")?,
            birth_witness: match fields.get("birth_witness") {
                None => None,
                Some(value) => {
                    let text = value.as_str()?;
                    if text.len() != 64
                        || !text
                            .bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                    {
                        return None;
                    }
                    Some(text.to_owned())
                }
            },
        };
        if result.workspace_id == result.pane_id
            || result.workspace_id == result.run_id
            || result.pane_id == result.run_id
        {
            return None;
        }
        Some(result)
    }
}
/// An exact formal-history selection; active opens continue to reject entry_id.
pub struct HistoryOpen {
    pub open: Open,
    pub entry_id: Uuid,
}
impl HistoryOpen {
    pub fn parse(mut value: Value) -> Option<Self> {
        let fields = value.as_object_mut()?;
        if fields.len() != 6 {
            return None;
        }
        let entry_id = parse_id(fields.remove("entry_id")?.as_str()?)?;
        Some(Self {
            open: Open::parse(value)?,
            entry_id,
        })
    }
}
pub struct Read {
    pub selection_id: Uuid,
    pub cursor: Option<Cursor>,
}
impl Read {
    pub fn parse(value: Value) -> Option<Self> {
        let fields = value.as_object()?;
        if !(1..=2).contains(&fields.len())
            || fields
                .keys()
                .any(|key| key != "selection_id" && key != "cursor")
        {
            return None;
        }
        let selection_id = parse_id(fields.get("selection_id")?.as_str()?)?;
        let cursor = match fields.get("cursor") {
            None => None,
            Some(value) => {
                let fields = value.as_object()?;
                if fields.len() != 2 {
                    return None;
                }
                Some(Cursor::new(
                    fields.get("offset")?.as_u64()?,
                    fields.get("revision")?.as_str()?.to_owned(),
                )?)
            }
        };
        Some(Self {
            selection_id,
            cursor,
        })
    }
}
pub fn close(value: Value) -> Option<Uuid> {
    let fields = value.as_object()?;
    if fields.len() != 1 {
        return None;
    }
    parse_id(fields.get("selection_id")?.as_str()?)
}
#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub kind: &'static str,
    pub text: String,
    pub name: Option<String>,
    pub at: Option<String>,
    pub error: Option<bool>,
    pub truncated: bool,
}
#[derive(Clone, Debug)]
pub struct Page {
    pub status: &'static str,
    pub reason: Option<&'static str>,
    pub entries: Vec<Entry>,
    pub cursor: Option<Cursor>,
    pub reset: bool,
    pub omitted_before: bool,
    pub clipped: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObservedState {
    Unknown,
    Idle,
    Working,
}
impl ObservedState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Idle => "idle",
            Self::Working => "working",
        }
    }
}
impl Page {
    pub fn encode(
        &self,
        id: u32,
        selection_id: Uuid,
        agent_id: &str,
        running: bool,
    ) -> Result<String, crate::json::Error> {
        self.encode_inner(id, selection_id, agent_id, running, ObservedState::Unknown)
    }
    pub fn encode_state(
        &self,
        id: u32,
        selection_id: Uuid,
        agent_id: &str,
        state: ObservedState,
    ) -> Result<String, crate::json::Error> {
        self.encode_inner(
            id,
            selection_id,
            agent_id,
            state == ObservedState::Working,
            state,
        )
    }
    fn encode_inner(
        &self,
        id: u32,
        selection_id: Uuid,
        agent_id: &str,
        running: bool,
        state: ObservedState,
    ) -> Result<String, crate::json::Error> {
        crate::json::encode(
            &json!({"id":id,"result":{"version":1,"selection_id":selection_id,"agent_id":agent_id,"status":self.status,"reason":self.reason,"entries":self.entries,"cursor":self.cursor,"reset":self.reset,"omitted_before":self.omitted_before,"clipped":self.clipped,"running":running,"state":state.as_str()}}),
            crate::json::Limits {
                input_bytes: FRAME_BYTES,
                output_bytes: FRAME_BYTES,
                max_depth: 8,
                max_nodes: 2048,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_requests_are_closed_and_cursor_is_verified() {
        let id = |n| Uuid::from_u128(n).to_string();
        let open = json!({"workspace_id":id(1),"pane_id":id(2),"run_id":id(3),"agent_id":"child-1","report_revision":id(4)});
        assert!(Open::parse(open.clone()).is_some());
        let mut witnessed = open.clone();
        witnessed["birth_witness"] = json!("ab".repeat(32));
        assert!(Open::parse(witnessed.clone()).is_some());
        witnessed["birth_witness"] = json!("AB".repeat(32));
        assert!(Open::parse(witnessed.clone()).is_none());
        witnessed["birth_witness"] = json!("ab".repeat(32));
        witnessed["entry_id"] = json!(id(8));
        assert!(HistoryOpen::parse(witnessed).is_none());
        let mut historical = open.clone();
        historical["entry_id"] = json!(id(8));
        assert!(HistoryOpen::parse(historical.clone()).is_some());
        assert!(Open::parse(historical.clone()).is_none());
        historical["path"] = json!("x");
        assert!(HistoryOpen::parse(historical).is_none());
        let mut extra = open;
        extra["path"] = json!("/not-allowed");
        assert!(Open::parse(extra).is_none());
        assert!(
            Read::parse(
                json!({"selection_id":id(5),"cursor":{"offset":1,"revision":"a".repeat(64)}})
            )
            .is_some()
        );
        assert!(Read::parse(json!({"selection_id":id(5),"cursor":null})).is_none());
        assert!(
            Read::parse(
                json!({"selection_id":id(5),"cursor":{"offset":1,"revision":"x".repeat(64)}})
            )
            .is_none()
        );
        assert!(close(json!({"selection_id":id(5),"extra":true})).is_none());
    }
    #[test]
    fn pending_has_no_invented_cursor_or_state() {
        let page = Page {
            status: "pending",
            reason: None,
            entries: Vec::new(),
            cursor: None,
            reset: false,
            omitted_before: false,
            clipped: false,
        };
        let encoded = page.encode(1, Uuid::from_u128(2), "child", true).unwrap();
        let value: Value = serde_json::from_str(&encoded).unwrap();
        assert!(value["result"]["cursor"].is_null());
        assert!(value["result"]["reason"].is_null());
        assert_eq!(value["result"]["state"], "unknown");
        for (state, name, running) in [
            (ObservedState::Working, "working", true),
            (ObservedState::Idle, "idle", false),
            (ObservedState::Unknown, "unknown", false),
        ] {
            let value: Value = serde_json::from_str(
                &page
                    .encode_state(1, Uuid::from_u128(2), "child", state)
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(value["result"]["state"], name);
            assert_eq!(value["result"]["running"], running);
        }
    }
}

#[cfg(test)]
mod provider_id_scope_tests {
    use super::*;
    #[test]
    fn child_read_accepts_scoped_provider_id_but_rejects_path() {
        let base = json!({"workspace_id":Uuid::from_u128(1),"pane_id":Uuid::from_u128(2),"run_id":Uuid::from_u128(3),"report_revision":Uuid::from_u128(4),"agent_id":"call:child.1"});
        assert!(Open::parse(base.clone()).is_some());
        let mut bad = base;
        bad["agent_id"] = json!("../outside");
        assert!(Open::parse(bad).is_none());
    }
}
