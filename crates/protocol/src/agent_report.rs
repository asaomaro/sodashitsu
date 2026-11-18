//! Bounded engine reports for one current pane run.
use crate::subagent_report;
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
        valid_id(id).then(|| Self(id.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub(crate) fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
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
    Subagent {
        session: SessionId,
        event: subagent_report::Event,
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
            name @ ("subagent_start" | "subagent_stop") if engine == Engine::Claude => {
                Some(Self::Subagent {
                    session,
                    event: subagent_report::Event::parse(name, fields)?,
                })
            }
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
            Self::Subagent { session, event } => event.encode(session),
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
    fn matches(&self, engine: Engine, session: &SessionId) -> bool {
        matches!(
            self,
            Self::Reported { engine: current, session: id, .. }
                if *current == engine && id == session
        )
    }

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
                if self.matches(engine, &session) {
                    *self = Self::Ended;
                }
            }
            Event::Subagent { .. } => {}
        }
    }
}

#[derive(Default)]
pub struct Reports {
    parent: State,
    children: subagent_report::Tracker,
}

impl Reports {
    pub fn apply(&mut self, event: Event) -> bool {
        match event {
            Event::Start {
                engine,
                ref session,
                ..
            } if !self.parent.matches(engine, session) => {
                self.children = subagent_report::Tracker::default();
            }
            Event::End {
                engine,
                ref session,
            } if self.parent.matches(engine, session) => {
                self.children = subagent_report::Tracker::default();
            }
            Event::Subagent { session, event } => {
                if !self.parent.matches(Engine::Claude, &session) {
                    return false;
                }
                self.children.apply(event);
                return true;
            }
            _ => {}
        }
        self.parent.apply(event);
        true
    }

    pub fn parent(&self) -> &State {
        &self.parent
    }

    pub fn children(&self) -> subagent_report::Snapshot {
        self.children.snapshot()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn children_belong_to_the_current_claude_parent_until_it_ends_or_changes() {
        let mut reports = Reports::default();
        let session = |id| SessionId::parse(id).unwrap();
        let launch = |parent, engine, source| Event::Start {
            engine,
            session: session(parent),
            source,
        };
        let start = |parent| Event::Subagent {
            session: session(parent),
            event: subagent_report::Event::Start {
                id: subagent_report::Id::parse("child_a").unwrap(),
                kind: subagent_report::Kind::parse("plugin:reviewer").unwrap(),
            },
        };
        let stop = |parent| Event::Subagent {
            session: session(parent),
            event: subagent_report::Event::Stop {
                id: subagent_report::Id::parse("child_a").unwrap(),
            },
        };

        assert!(!reports.apply(start("p1")));
        assert!(reports.apply(launch("p1", Engine::Claude, Source::Startup)));
        assert_eq!(reports.children().count, None);
        assert!(reports.apply(stop("p1")));
        assert_eq!(reports.children().count, None);
        assert!(reports.apply(start("p1")));
        assert!(reports.apply(launch("p1", Engine::Claude, Source::Resume)));
        assert_eq!(reports.children().count, Some(1));
        assert!(!reports.apply(stop("p2")));
        assert_eq!(reports.children().count, Some(1));
        assert!(reports.apply(stop("p1")));
        assert_eq!(reports.children().count, Some(0));
        assert!(reports.apply(start("p1")));

        assert!(reports.apply(Event::End {
            engine: Engine::Claude,
            session: session("p2"),
        }));
        assert_eq!(reports.children().count, Some(1));
        assert!(reports.apply(Event::End {
            engine: Engine::Claude,
            session: session("p1"),
        }));
        assert!(matches!(reports.parent(), State::Ended));
        assert!(!reports.apply(start("p1")));
        assert!(reports.apply(launch("p1", Engine::Claude, Source::Resume)));
        assert_eq!(reports.children().count, None);
        assert!(reports.apply(start("p1")));
        assert!(reports.apply(launch("p2", Engine::Claude, Source::Clear)));
        assert_eq!(reports.children().count, None);
        assert!(reports.apply(start("p2")));
        assert!(!reports.apply(stop("p1")));
        assert_eq!(reports.children().count, Some(1));
        assert!(reports.apply(launch("p2", Engine::Codex, Source::Startup)));
        assert!(!reports.apply(start("p2")));
        assert_eq!(reports.children().count, None);
    }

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
