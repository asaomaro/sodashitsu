//! Bounded engine reports for one current pane run.
use crate::subagent_report;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const INPUT_WAIT_TTL: Duration = Duration::from_secs(15);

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputActivity {
    Waiting,
    Resumed,
}

impl InputActivity {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "waiting" => Some(Self::Waiting),
            "resumed" => Some(Self::Resumed),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Resumed => "resumed",
        }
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
    InputActivity {
        engine: Engine,
        session: SessionId,
        state: InputActivity,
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
            "input_activity" if fields.len() == 4 => Some(Self::InputActivity {
                engine,
                session,
                state: InputActivity::parse(fields.get("state")?.as_str()?)?,
            }),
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
            Self::InputActivity {
                engine,
                session,
                state,
            } => json!({
                "type":"input_activity", "engine":engine.as_str(),
                "session_id":session.as_str(), "state":state.as_str(),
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
            Event::InputActivity { .. } | Event::Subagent { .. } => {}
        }
    }
}

/// An input-waiting observation belongs to the pane run that owns its reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitingGeneration(u64);

#[derive(Default)]
pub struct Reports {
    parent: State,
    children: subagent_report::Tracker,
    waiting_since: Option<Instant>,
    waiting_generation: u64,
}

impl Reports {
    pub fn changes_parent(&self, event: &Event) -> bool {
        match event {
            Event::Start {
                engine, session, ..
            } => !self.parent.matches(*engine, session),
            Event::End { engine, session } => self.parent.matches(*engine, session),
            Event::InputActivity { .. } | Event::Subagent { .. } => false,
        }
    }

    pub fn apply(&mut self, event: Event) -> bool {
        if self.changes_parent(&event) {
            self.children = subagent_report::Tracker::default();
            self.clear_input_waiting();
        }
        match event {
            Event::Subagent { session, event } => {
                if !self.parent.matches(Engine::Claude, &session) {
                    return false;
                }
                self.children.apply(event);
            }
            Event::InputActivity {
                engine,
                session,
                state,
            } => {
                if !self.parent.matches(engine, &session) {
                    return false;
                }
                match state {
                    InputActivity::Waiting if engine == Engine::Claude => {
                        self.clear_input_waiting();
                        let Some(next) = self.waiting_generation.checked_add(1) else {
                            return false;
                        };
                        self.waiting_generation = next;
                        self.waiting_since = Some(Instant::now());
                    }
                    InputActivity::Waiting => return false,
                    InputActivity::Resumed => self.clear_input_waiting(),
                }
            }
            event => {
                if matches!(event, Event::Start { .. }) {
                    self.clear_input_waiting();
                }
                self.parent.apply(event);
            }
        }
        true
    }

    pub fn clear_input_waiting(&mut self) {
        self.waiting_since = None;
    }

    /// Compare the generation only within the current pane and run.
    pub fn input_waiting_at(&self, now: Instant) -> Option<WaitingGeneration> {
        self.input_waiting(now).map(|(generation, _)| generation)
    }

    /// A retained official notification is a candidate for a new physical observation.
    /// It does not extend the directly usable waiting deadline.
    pub fn input_waiting_candidate(&self) -> Option<WaitingGeneration> {
        self.waiting_since
            .map(|_| WaitingGeneration(self.waiting_generation))
    }

    /// The deadline stays tied to the observation chosen for the input.
    pub fn input_waiting(&self, now: Instant) -> Option<(WaitingGeneration, Instant)> {
        let received = self.waiting_since?;
        let elapsed = now.checked_duration_since(received)?;
        (elapsed < INPUT_WAIT_TTL).then_some((
            WaitingGeneration(self.waiting_generation),
            received + INPUT_WAIT_TTL,
        ))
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
    fn input_waiting_is_current_fresh_and_revoked_separately_from_parent_changes() {
        let mut reports = Reports::default();
        let session = |id| SessionId::parse(id).unwrap();
        let launch = |engine, id, source| Event::Start {
            engine,
            session: session(id),
            source,
        };
        let activity = |engine, id, state| Event::InputActivity {
            engine,
            session: session(id),
            state,
        };
        let waiting = || activity(Engine::Claude, "a", InputActivity::Waiting);
        let before = Instant::now();
        assert!(!reports.apply(waiting()));
        assert!(reports.apply(launch(Engine::Claude, "a", Source::Startup)));
        assert!(!reports.changes_parent(&waiting()));
        assert!(reports.apply(waiting()));
        let received = reports.waiting_since.unwrap();
        let first = reports.input_waiting_at(received).unwrap();
        assert!(received >= before);
        assert_eq!(reports.input_waiting_at(received + INPUT_WAIT_TTL), None);
        assert_eq!(reports.input_waiting_candidate(), Some(first));
        assert_eq!(
            reports.input_waiting_at(received + INPUT_WAIT_TTL - Duration::from_nanos(1)),
            Some(first)
        );
        for event in [
            activity(Engine::Codex, "a", InputActivity::Resumed),
            activity(Engine::Claude, "previous", InputActivity::Resumed),
            Event::End {
                engine: Engine::Claude,
                session: session("previous"),
            },
        ] {
            let _ = reports.apply(event);
            assert_eq!(reports.input_waiting_at(received), Some(first));
        }
        assert!(reports.apply(activity(Engine::Claude, "a", InputActivity::Resumed)));
        assert_eq!(reports.input_waiting_at(Instant::now()), None);
        assert!(reports.apply(waiting()));
        assert_ne!(reports.input_waiting_at(Instant::now()), Some(first));
        reports.clear_input_waiting();
        assert!(reports.input_waiting_at(Instant::now()).is_none());
        assert!(reports.input_waiting_candidate().is_none());
        assert!(reports.apply(waiting()));
        let resume = launch(Engine::Claude, "a", Source::Resume);
        assert!(!reports.changes_parent(&resume));
        assert!(reports.apply(resume));
        assert!(reports.input_waiting_at(Instant::now()).is_none());
        assert!(reports.apply(waiting()));
        assert!(reports.apply(Event::End {
            engine: Engine::Claude,
            session: session("a")
        }));
        assert!(reports.input_waiting_at(Instant::now()).is_none());
        assert!(!reports.apply(waiting()));
        assert!(reports.apply(launch(Engine::Codex, "a", Source::Startup)));
        assert!(!reports.apply(activity(Engine::Codex, "a", InputActivity::Waiting)));
        assert!(reports.apply(activity(Engine::Codex, "a", InputActivity::Resumed)));
        assert!(reports.input_waiting_at(Instant::now()).is_none());
    }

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
