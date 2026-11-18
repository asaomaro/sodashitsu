//! Bounded engine reports for one current pane run.
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Claude,
    Codex,
}

impl Engine {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Startup,
    Resume,
    Clear,
    Compact,
    Fork,
}

impl Source {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "startup" => Some(Self::Startup),
            "resume" => Some(Self::Resume),
            "clear" => Some(Self::Clear),
            "compact" => Some(Self::Compact),
            "fork" => Some(Self::Fork),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Startup => "startup",
            Self::Resume => "resume",
            Self::Clear => "clear",
            Self::Compact => "compact",
            Self::Fork => "fork",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct SessionId(String);

impl SessionId {
    pub fn parse(id: &str) -> Option<Self> {
        (1..=128)
            .contains(&id.len())
            .then_some(id)?
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            .then(|| Self(id.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub enum Event {
    Start {
        engine: Engine,
        session: SessionId,
        source: Source,
    },
    End {
        engine: Engine,
        session: SessionId,
    },
}

impl Event {
    pub(crate) fn parse(value: &Value) -> Option<Self> {
        let fields = value.as_object()?;
        let engine = Engine::parse(fields.get("engine")?.as_str()?)?;
        let session = SessionId::parse(fields.get("session_id")?.as_str()?)?;
        match fields.get("type")?.as_str()? {
            "start" if fields.len() == 4 => Some(Self::Start {
                engine,
                session,
                source: Source::parse(fields.get("source")?.as_str()?)?,
            }),
            "end" if fields.len() == 3 => Some(Self::End { engine, session }),
            _ => None,
        }
    }

    pub(crate) fn encode(&self) -> Value {
        match self {
            Self::Start {
                engine,
                session,
                source,
            } => json!({
                "type":"start", "engine":engine.as_str(),
                "session_id":session.as_str(), "source":source.as_str(),
            }),
            Self::End { engine, session } => json!({
                "type":"end", "engine":engine.as_str(), "session_id":session.as_str(),
            }),
        }
    }
}

#[derive(Clone, Default)]
pub enum State {
    #[default]
    Unreported,
    Reported {
        engine: Engine,
        session: SessionId,
        source: Source,
    },
    Ended,
}

impl State {
    pub fn apply(&mut self, event: Event) {
        match event {
            Event::Start {
                engine,
                session,
                source,
            } => {
                *self = Self::Reported {
                    engine,
                    session,
                    source,
                };
            }
            Event::End { engine, session } => {
                if matches!(
                    self,
                    Self::Reported { engine: current, session: id, .. }
                        if *current == engine && *id == session
                ) {
                    *self = Self::Ended;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_current_matching_end_can_clear_a_report() {
        let mut state = State::default();
        let claude = Engine::Claude;
        let codex = Engine::Codex;
        let old = || SessionId::parse("thr_old123").unwrap();
        let new = || SessionId::parse("thr_new456").unwrap();
        state.apply(Event::End {
            engine: claude,
            session: old(),
        });
        assert!(matches!(state, State::Unreported));
        state.apply(Event::Start {
            engine: claude,
            session: old(),
            source: Source::Startup,
        });
        state.apply(Event::Start {
            engine: claude,
            session: new(),
            source: Source::Clear,
        });
        state.apply(Event::End {
            engine: claude,
            session: old(),
        });
        state.apply(Event::End {
            engine: codex,
            session: new(),
        });
        assert!(matches!(
            &state,
            State::Reported { engine: Engine::Claude, session, source: Source::Clear } if session == &new()
        ));
        state.apply(Event::Start {
            engine: claude,
            session: new(),
            source: Source::Resume,
        });
        assert!(matches!(
            &state,
            State::Reported { engine: Engine::Claude, session, source: Source::Resume }
                if session == &new()
        ));
        state.apply(Event::End {
            engine: claude,
            session: new(),
        });
        state.apply(Event::End {
            engine: claude,
            session: new(),
        });
        assert!(matches!(state, State::Ended));
        state.apply(Event::Start {
            engine: codex,
            session: old(),
            source: Source::Resume,
        });
        assert!(matches!(
            state,
            State::Reported { engine: Engine::Codex, session, source: Source::Resume }
                if session == old()
        ));
    }

    #[test]
    fn opaque_session_ids_are_bounded_and_do_not_admit_paths() {
        assert!(SessionId::parse(&"a".repeat(128)).is_some());
        assert!(SessionId::parse("thr_A-012").is_some());
        for invalid in ["", "../id", "a.b", "id/slash", "space id", "id\0", "会話"] {
            assert!(SessionId::parse(invalid).is_none());
        }
        assert!(SessionId::parse(&"a".repeat(129)).is_none());
    }
}
