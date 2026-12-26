//! Numeric usage results for one current agent run.
use crate::json::{self as wire, Limits};
use serde_json::{Value, json};
use uuid::Uuid;

pub const MAX_TOKENS: u64 = 9_007_199_254_740_991;
pub const REPLY_BYTES: usize = 8192;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub reasoning: Option<u64>,
    pub total: u64,
}

impl Tokens {
    fn valid(self) -> bool {
        [
            self.input,
            self.output,
            self.cache_read,
            self.cache_write,
            self.total,
        ]
        .into_iter()
        .chain(self.reasoning)
        .all(|value| value <= MAX_TOKENS)
    }

    fn wire(self) -> Value {
        json!({
            "input":self.input,"output":self.output,"cache_read":self.cache_read,
            "cache_write":self.cache_write,"reasoning":self.reasoning,"total":self.total,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model(String);

impl Model {
    pub fn parse(text: &str) -> Option<Self> {
        if !(1..=128).contains(&text.len()) || !text.as_bytes()[0].is_ascii_alphanumeric() {
            return None;
        }
        let (base, suffix) = match text.find('[') {
            Some(idx) => {
                let rest = &text[idx + 1..];
                let inner = rest.strip_suffix(']')?;
                if !(1..=8).contains(&inner.len())
                    || !inner.bytes().all(|b| b.is_ascii_alphanumeric())
                {
                    return None;
                }
                (&text[..idx], Some(inner))
            }
            None => (text, None),
        };
        let _ = suffix;
        (!base.is_empty()
            && base
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b)))
        .then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextTokens {
    pub tokens: u64,
    pub window: Option<u64>,
}

impl ContextTokens {
    fn valid(self) -> bool {
        self.tokens <= MAX_TOKENS
            && self
                .window
                .is_none_or(|window| (1..=MAX_TOKENS).contains(&window))
    }

    fn wire(self) -> Value {
        json!({"tokens":self.tokens,"window":self.window})
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct CopilotUsage {
    pub model: Option<Model>,
    pub tokens: Tokens,
    pub context: ContextTokens,
    pub nano_aiu: u64,
    pub premium_requests: Option<u64>,
    pub updated_at: Option<i64>,
}

impl CopilotUsage {
    fn valid(&self) -> bool {
        self.tokens.valid()
            && self.context.valid()
            && self.nano_aiu <= MAX_TOKENS
            && self
                .premium_requests
                .is_none_or(|value| value <= MAX_TOKENS)
            && self
                .updated_at
                .is_none_or(|time| time.unsigned_abs() <= MAX_TOKENS)
    }

    fn wire(self) -> Value {
        let mut usage = json!({
            "engine":"copilot","basis":"transcript","model":self.model.as_ref().map(Model::as_str),
            "tokens":self.tokens.wire(),"breakdown":null,"context":self.context.wire(),
            "updated_at":self.updated_at,
        });
        if self.nano_aiu > 0 {
            usage["credits"] =
                json!({"unit":"aic","amount":self.nano_aiu as f64 / 1_000_000_000.0});
        }
        if let Some(requests) = self.premium_requests {
            usage["premium_requests"] = json!(requests);
        }
        usage
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct AgyUsage {
    pub model: Option<Model>,
    pub tokens: Tokens,
    pub updated_at: Option<i64>,
}
impl AgyUsage {
    fn valid(&self) -> bool {
        self.tokens.valid()
            && self
                .updated_at
                .is_none_or(|time| time.unsigned_abs() <= MAX_TOKENS)
    }
    fn wire(self) -> Value {
        json!({"engine":"agy","basis":"transcript","model":self.model.as_ref().map(Model::as_str),
            "tokens":self.tokens.wire(),"breakdown":null,"context":null,"updated_at":self.updated_at})
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct MuseUsage {
    pub model: Option<Model>,
    pub tokens: Tokens,
    pub updated_at: Option<i64>,
}
impl MuseUsage {
    fn valid(&self) -> bool {
        self.tokens.valid()
            && self
                .updated_at
                .is_none_or(|time| time.unsigned_abs() <= MAX_TOKENS)
    }
    fn wire(self) -> Value {
        json!({"engine":"muse","basis":"transcript","model":self.model.as_ref().map(Model::as_str),
            "tokens":self.tokens.wire(),"breakdown":null,"context":null,"updated_at":self.updated_at})
    }
}

fn provider_tokens_valid(t: Tokens) -> bool {
    t.valid()
        && t.input
            .checked_add(t.cache_read)
            .and_then(|n| n.checked_add(t.cache_write))
            .and_then(|n| n.checked_add(t.output))
            == Some(t.total)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrokUsage {
    pub tokens: Tokens,
    pub cost_ticks: Option<u64>,
    pub cost_partial: bool,
    pub updated_at: i64,
}
impl GrokUsage {
    fn valid(&self) -> bool {
        provider_tokens_valid(self.tokens)
            && self.cost_ticks.is_none_or(|n| n <= MAX_TOKENS)
            && self.updated_at >= 0
            && self.updated_at.unsigned_abs() <= MAX_TOKENS
    }
    fn wire(self) -> Value {
        let mut value = json!({"engine":"grok","basis":"cumulative","model":null,"tokens":self.tokens.wire(),"breakdown":null,"context":null,"updated_at":self.updated_at});
        if let Some(ticks) = self.cost_ticks.filter(|n| *n > 0) {
            value["cost_usd"] = json!(ticks as f64 / 10_000_000_000.0);
        }
        if self.cost_partial {
            value["cost_partial"] = json!(true);
        }
        value
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorUsage {
    pub model: Option<crate::cursor_usage_report::ModelLabel>,
    pub effort: Option<crate::cursor_usage_report::Effort>,
    pub tokens: Option<Tokens>,
    pub updated_at: i64,
}
impl CursorUsage {
    fn valid(&self) -> bool {
        (self.tokens.is_some() || self.model.is_some() || self.effort.is_some())
            && self.tokens.is_none_or(provider_tokens_valid)
            && self.updated_at >= 0
            && self.updated_at.unsigned_abs() <= MAX_TOKENS
    }
    fn wire(self) -> Value {
        let mut value = json!({"engine":"cursor","basis":"transcript","source":"hook","model":self.model.as_ref().map(|m|m.as_str()),"tokens":self.tokens.map(Tokens::wire),"breakdown":null,"context":null,"updated_at":self.updated_at});
        if let Some(effort) = self.effort {
            value["effort"] = json!(effort.as_str());
        }
        value
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Usage {
    Transcript {
        model: Option<Model>,
        tokens: Tokens,
        main: Tokens,
        subagents: Tokens,
        subagent_files: Option<u64>,
        updated_at: Option<i64>,
    },
    Cumulative {
        model: Option<Model>,
        tokens: Tokens,
        context: Option<ContextTokens>,
        updated_at: Option<i64>,
    },
}

impl Usage {
    fn valid(&self) -> bool {
        match self {
            Self::Transcript {
                tokens,
                main,
                subagents,
                subagent_files,
                updated_at,
                ..
            } => {
                tokens.valid()
                    && main.valid()
                    && subagents.valid()
                    && subagent_files.is_none_or(|count| count <= MAX_TOKENS)
                    && updated_at.is_none_or(|time| time.unsigned_abs() <= MAX_TOKENS)
            }
            Self::Cumulative {
                tokens,
                context,
                updated_at,
                ..
            } => {
                tokens.valid()
                    && context.is_none_or(ContextTokens::valid)
                    && updated_at.is_none_or(|time| time.unsigned_abs() <= MAX_TOKENS)
            }
        }
    }

    fn wire(self) -> Value {
        match self {
            Self::Transcript {
                model,
                tokens,
                main,
                subagents,
                subagent_files,
                updated_at,
            } => {
                let mut child = subagents.wire();
                child["files"] = json!(subagent_files);
                json!({
                    "engine":"claude","basis":"transcript","model":model.as_ref().map(Model::as_str),
                    "tokens":tokens.wire(),"breakdown":{"main":main.wire(),"subagents":child},
                    "context":null,"updated_at":updated_at,
                })
            }
            Self::Cumulative {
                model,
                tokens,
                context,
                updated_at,
            } => json!({
                "engine":"codex","basis":"cumulative","model":model.as_ref().map(Model::as_str),
                "tokens":tokens.wire(),"breakdown":null,
                "context":context.map(ContextTokens::wire),
                "updated_at":updated_at,
            }),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum State {
    Recorded(Usage),
    Copilot {
        usage: Option<CopilotUsage>,
        scanning: bool,
        updates_stopped: bool,
    },
    Agy {
        usage: Option<AgyUsage>,
        scanning: bool,
        updates_stopped: bool,
    },
    Muse {
        usage: Option<MuseUsage>,
        scanning: bool,
        updates_stopped: bool,
    },
    Grok {
        usage: Option<GrokUsage>,
    },
    Cursor {
        usage: Option<CursorUsage>,
    },
    Unreported,
    Unavailable,
    NotRecorded,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Reading {
    pub state: State,
    pub partial: bool,
}

impl Reading {
    pub fn encode(self, workspace: Uuid, pane: Uuid, run: Uuid) -> Result<String, wire::Error> {
        encode(&self.value(workspace, pane, run)?, 6)
    }

    pub fn encode_reply(
        self,
        id: u32,
        workspace: Uuid,
        pane: Uuid,
        run: Uuid,
    ) -> Result<String, wire::Error> {
        let reading = self.value(workspace, pane, run)?;
        encode(&json!({"id":id,"result":reading}), 7)
    }

    fn value(self, workspace: Uuid, pane: Uuid, run: Uuid) -> Result<Value, wire::Error> {
        if [workspace, pane, run].iter().any(Uuid::is_nil) {
            return Err(wire::Error::InvalidJson);
        }
        let mut progress = None;
        let partial = self.partial || matches!(&self.state, State::Cursor { usage: Some(_) });
        let (status, usage) = match self.state {
            State::Recorded(value) if value.valid() => ("recorded", value.wire()),
            State::Recorded(_) => return Err(wire::Error::InvalidJson),
            State::Copilot {
                usage,
                scanning,
                updates_stopped,
            } => {
                progress = Some((scanning, updates_stopped));
                match usage {
                    Some(value) if value.valid() => ("recorded", value.wire()),
                    Some(_) => return Err(wire::Error::InvalidJson),
                    None => ("not_recorded", Value::Null),
                }
            }
            State::Agy {
                usage,
                scanning,
                updates_stopped,
            } => {
                progress = Some((scanning, updates_stopped));
                match usage {
                    Some(value) if value.valid() => ("recorded", value.wire()),
                    Some(_) => return Err(wire::Error::InvalidJson),
                    None => ("not_recorded", Value::Null),
                }
            }
            State::Muse {
                usage,
                scanning,
                updates_stopped,
            } => {
                progress = Some((scanning, updates_stopped));
                match usage {
                    Some(value) if value.valid() => ("recorded", value.wire()),
                    Some(_) => return Err(wire::Error::InvalidJson),
                    None => ("not_recorded", Value::Null),
                }
            }
            State::Grok { usage } => match usage {
                Some(value) if value.valid() => ("recorded", value.wire()),
                Some(_) => return Err(wire::Error::InvalidJson),
                None => ("not_recorded", Value::Null),
            },
            State::Cursor { usage } => match usage {
                Some(value) if value.valid() => ("recorded", value.wire()),
                Some(_) => return Err(wire::Error::InvalidJson),
                None => ("not_recorded", Value::Null),
            },
            State::Unreported => ("unreported", Value::Null),
            State::Unavailable => ("unavailable", Value::Null),
            State::NotRecorded => ("not_recorded", Value::Null),
        };
        let mut result = json!({"version":1,"workspace_id":workspace,"pane_id":pane,"run_id":run,
                                "status":status,"usage":usage,"partial":partial});
        if let Some((scanning, updates_stopped)) = progress {
            result["scanning"] = json!(scanning);
            result["updates_stopped"] = json!(updates_stopped);
        }
        Ok(result)
    }
}

fn encode(value: &Value, max_depth: usize) -> Result<String, wire::Error> {
    wire::encode(
        value,
        Limits {
            input_bytes: REPLY_BYTES,
            output_bytes: REPLY_BYTES,
            max_depth,
            max_nodes: 80,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grok_cost_is_converted_once_and_cursor_metadata_has_no_numeric_zero() {
        let id = Uuid::from_u128(1);
        let grok = Reading {
            state: State::Grok {
                usage: Some(GrokUsage {
                    tokens: Tokens {
                        input: 85,
                        output: 20,
                        cache_read: 10,
                        cache_write: 5,
                        reasoning: Some(2),
                        total: 120,
                    },
                    cost_ticks: Some(1_000_000_000),
                    cost_partial: true,
                    updated_at: 5,
                }),
            },
            partial: false,
        };
        let value: Value = serde_json::from_str(&grok.encode(id, id, id).unwrap()).unwrap();
        assert_eq!(value["usage"]["cost_usd"], json!(0.1));
        assert_eq!(value["usage"]["cost_partial"], true);
        let cursor = Reading {
            state: State::Cursor {
                usage: Some(CursorUsage {
                    model: Some(crate::cursor_usage_report::ModelLabel::parse("モデル").unwrap()),
                    effort: None,
                    tokens: None,
                    updated_at: 5,
                }),
            },
            partial: false,
        };
        let value: Value = serde_json::from_str(&cursor.encode(id, id, id).unwrap()).unwrap();
        assert_eq!(value["partial"], true);
        assert!(value["usage"]["tokens"].is_null());
    }

    #[test]
    fn muse_recorded_usage_has_no_context_or_credit() {
        let id = Uuid::from_u128(1);
        let reading = Reading {
            state: State::Muse {
                usage: Some(MuseUsage {
                    model: None,
                    tokens: Tokens::default(),
                    updated_at: None,
                }),
                scanning: false,
                updates_stopped: false,
            },
            partial: false,
        };
        let value: Value = serde_json::from_str(&reading.encode(id, id, id).unwrap()).unwrap();
        assert_eq!(value["usage"]["engine"], "muse");
        assert_eq!(value["usage"]["basis"], "transcript");
        assert!(value["usage"]["context"].is_null());
        assert!(value["usage"]["breakdown"].is_null());
        assert!(value["usage"].get("credits").is_none());
    }

    #[test]
    fn agy_recorded_usage_has_no_context_or_credit() {
        let reading = Reading {
            state: State::Agy {
                usage: Some(AgyUsage {
                    model: None,
                    tokens: Tokens::default(),
                    updated_at: None,
                }),
                scanning: false,
                updates_stopped: false,
            },
            partial: false,
        };
        let id = Uuid::from_u128(1);
        let value: Value = serde_json::from_str(&reading.encode(id, id, id).unwrap()).unwrap();
        assert_eq!(value["usage"]["engine"], "agy");
        assert_eq!(value["usage"]["basis"], "transcript");
        assert!(value["usage"]["breakdown"].is_null());
        assert!(value["usage"]["context"].is_null());
        assert!(value["usage"].get("credits").is_none());
    }

    #[test]
    fn pane_usage_payload_carries_only_current_ids_and_numeric_summary() {
        let workspace = Uuid::from_u128(1);
        let pane = Uuid::from_u128(2);
        let run = Uuid::from_u128(3);
        let state = State::Recorded(Usage::Cumulative {
            model: Model::parse("gpt-6.2-test"),
            tokens: Tokens {
                total: MAX_TOKENS,
                ..Tokens::default()
            },
            context: Some(ContextTokens {
                tokens: 90,
                window: Some(100),
            }),
            updated_at: None,
        });
        let encoded = Reading {
            state,
            partial: true,
        }
        .encode(workspace, pane, run)
        .unwrap();
        let reply: Value = serde_json::from_str(&encoded).unwrap();
        assert_eq!(reply["workspace_id"], workspace.to_string());
        assert_eq!(reply["pane_id"], pane.to_string());
        assert_eq!(reply["run_id"], run.to_string());
        assert_eq!(reply["status"], "recorded");
        assert_eq!(reply["usage"]["basis"], "cumulative");
        assert!(reply["usage"].get("updated_at").unwrap().is_null());
        assert_eq!(reply["usage"]["tokens"]["total"], MAX_TOKENS);
        assert_eq!(reply["usage"]["context"], json!({"tokens":90,"window":100}));
        assert_eq!(reply.as_object().unwrap().len(), 7);
        assert!(!encoded.contains("transcript_path"));
        assert!(Model::parse("/tmp/agent").is_none());
        let excessive = Usage::Cumulative {
            model: None,
            tokens: Tokens {
                total: MAX_TOKENS + 1,
                ..Tokens::default()
            },
            context: None,
            updated_at: None,
        };
        assert!(
            Reading {
                state: State::Recorded(excessive),
                partial: false
            }
            .encode(workspace, pane, run)
            .is_err()
        );
        assert!(
            Reading {
                state: State::Unavailable,
                partial: false
            }
            .encode(Uuid::nil(), pane, run)
            .is_err()
        );
    }

    #[test]
    fn transcript_reply_carries_nullable_provenance_and_bounded_values() {
        let ids = [Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3)];
        let reading = |updated_at, subagent_files| Reading {
            state: State::Recorded(Usage::Transcript {
                model: None,
                tokens: Tokens::default(),
                main: Tokens::default(),
                subagents: Tokens::default(),
                subagent_files,
                updated_at,
            }),
            partial: true,
        };
        let value: Value = serde_json::from_str(
            &reading(Some(-123), Some(2))
                .encode_reply(1, ids[0], ids[1], ids[2])
                .unwrap(),
        )
        .unwrap();
        assert_eq!(value["result"]["usage"]["updated_at"], -123);
        assert_eq!(
            value["result"]["usage"]["breakdown"]["subagents"]["files"],
            2
        );
        let value: Value =
            serde_json::from_str(&reading(None, None).encode(ids[0], ids[1], ids[2]).unwrap())
                .unwrap();
        assert!(value["usage"]["updated_at"].is_null());
        assert!(value["usage"]["breakdown"]["subagents"]["files"].is_null());
        assert!(
            reading(Some((MAX_TOKENS + 1) as i64), None)
                .encode(ids[0], ids[1], ids[2])
                .is_err()
        );
        assert!(
            reading(None, Some(MAX_TOKENS + 1))
                .encode(ids[0], ids[1], ids[2])
                .is_err()
        );
    }
}
