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
        ((1..=128).contains(&text.len())
            && text.as_bytes()[0].is_ascii_alphanumeric()
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)))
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
    pub updated_at: i64,
}

impl CopilotUsage {
    fn valid(&self) -> bool {
        self.tokens.valid()
            && self.context.valid()
            && self.nano_aiu <= MAX_TOKENS
            && self
                .premium_requests
                .is_none_or(|value| value <= MAX_TOKENS)
            && self.updated_at.unsigned_abs() <= MAX_TOKENS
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
pub enum Usage {
    Transcript {
        model: Option<Model>,
        tokens: Tokens,
        main: Tokens,
        subagents: Tokens,
    },
    Cumulative {
        model: Option<Model>,
        tokens: Tokens,
        context: Option<ContextTokens>,
    },
}

impl Usage {
    fn valid(&self) -> bool {
        match self {
            Self::Transcript {
                tokens,
                main,
                subagents,
                ..
            } => tokens.valid() && main.valid() && subagents.valid(),
            Self::Cumulative {
                tokens, context, ..
            } => tokens.valid() && context.is_none_or(ContextTokens::valid),
        }
    }

    fn wire(self) -> Value {
        match self {
            Self::Transcript {
                model,
                tokens,
                main,
                subagents,
            } => json!({
                "engine":"claude","basis":"transcript","model":model.as_ref().map(Model::as_str),
                "tokens":tokens.wire(),"breakdown":{"main":main.wire(),"subagents":subagents.wire()},
                "context":null,
            }),
            Self::Cumulative {
                model,
                tokens,
                context,
            } => json!({
                "engine":"codex","basis":"cumulative","model":model.as_ref().map(Model::as_str),
                "tokens":tokens.wire(),"breakdown":null,
                "context":context.map(ContextTokens::wire),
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
            State::Unreported => ("unreported", Value::Null),
            State::Unavailable => ("unavailable", Value::Null),
            State::NotRecorded => ("not_recorded", Value::Null),
        };
        let mut result = json!({"version":1,"workspace_id":workspace,"pane_id":pane,"run_id":run,
                                "status":status,"usage":usage,"partial":self.partial});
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
            max_nodes: 64,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
