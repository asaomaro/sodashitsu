//! Bounded engine reports for one current pane run.
use crate::subagent_report;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};
use uuid::Uuid;

const INPUT_WAIT_TTL: Duration = Duration::from_secs(15);
const MAX_CODEX_TURNS: usize = 256;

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

/// Engines that can identify the conversation running in a pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportedEngine {
    Core(Engine),
    Copilot,
    Agy,
    Muse,
    Grok,
    Cursor,
}

impl From<Engine> for ReportedEngine {
    fn from(engine: Engine) -> Self {
        Self::Core(engine)
    }
}

impl ReportedEngine {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "copilot" => Some(Self::Copilot),
            "agy" => Some(Self::Agy),
            "muse" => Some(Self::Muse),
            "grok" => Some(Self::Grok),
            "cursor" => Some(Self::Cursor),
            name => Engine::parse(name).map(Self::Core),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Core(engine) => engine.as_str(),
            Self::Copilot => "copilot",
            Self::Agy => "agy",
            Self::Muse => "muse",
            Self::Grok => "grok",
            Self::Cursor => "cursor",
        }
    }

    pub fn parse_session(self, id: &str) -> Option<SessionId> {
        match self {
            Self::Core(_) => SessionId::parse(id),
            Self::Copilot => CopilotSessionId::parse(id).map(|session| session.0),
            Self::Agy => AgySessionId::parse(id).map(|session| session.0),
            Self::Muse => MuseSessionId::parse(id).map(|session| session.0),
            Self::Grok => GrokSessionId::parse(id).map(|session| session.0),
            Self::Cursor => CursorSessionId::parse(id).map(|session| session.0),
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

#[derive(Clone, PartialEq, Eq)]
pub struct CopilotSessionId(SessionId);

impl CopilotSessionId {
    pub fn parse(id: &str) -> Option<Self> {
        let uuid = Uuid::parse_str(id).ok()?;
        (!uuid.is_nil() && uuid.to_string().eq_ignore_ascii_case(id))
            .then(|| Self(SessionId(id.to_owned())))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct AgySessionId(SessionId);
impl AgySessionId {
    pub fn parse(id: &str) -> Option<Self> {
        let uuid = Uuid::parse_str(id).ok()?;
        (!uuid.is_nil() && uuid.to_string().eq_ignore_ascii_case(id))
            .then(|| Self(SessionId(id.to_owned())))
    }
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct MuseSessionId(SessionId);
impl MuseSessionId {
    pub fn parse(id: &str) -> Option<Self> {
        let uuid = Uuid::parse_str(id).ok()?;
        (uuid.get_version_num() == 7
            && uuid.get_variant() == uuid::Variant::RFC4122
            && uuid.to_string().eq_ignore_ascii_case(id))
        .then(|| Self(SessionId(id.to_owned())))
    }
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

macro_rules! provider_uuid {
    ($name:ident) => {
        #[derive(Clone, PartialEq, Eq)]
        pub struct $name(SessionId);
        impl $name {
            pub fn parse(id: &str) -> Option<Self> {
                let uuid = Uuid::parse_str(id).ok()?;
                (!uuid.is_nil() && uuid.to_string().eq_ignore_ascii_case(id))
                    .then(|| Self(SessionId(id.to_owned())))
            }
            pub fn as_str(&self) -> &str {
                self.0.as_str()
            }
        }
    };
}
provider_uuid!(GrokSessionId);
provider_uuid!(CursorSessionId);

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

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TurnId(String);

impl TurnId {
    pub fn parse(id: &str) -> Option<Self> {
        valid_id(id).then(|| Self(id.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CodexTurnActivity {
    Submitted,
    Stopped,
    Continued,
}

impl CodexTurnActivity {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "submitted" => Some(Self::Submitted),
            "stopped" => Some(Self::Stopped),
            "continued" => Some(Self::Continued),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Submitted => "submitted",
            Self::Stopped => "stopped",
            Self::Continued => "continued",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaudeTurnActivity {
    Submitted,
    Stopped,
}

impl ClaudeTurnActivity {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "submitted" => Some(Self::Submitted),
            "stopped" => Some(Self::Stopped),
            _ => None,
        }
    }
    fn as_str(self) -> &'static str {
        match self {
            Self::Submitted => "submitted",
            Self::Stopped => "stopped",
        }
    }
}

pub enum Event {
    Start {
        engine: Engine,
        session: SessionId,
        source: Source,
    },
    CopilotStart {
        session: CopilotSessionId,
    },
    AgyStart {
        session: AgySessionId,
    },
    MuseStart {
        session: MuseSessionId,
        source: Source,
    },
    GrokStart {
        session: GrokSessionId,
    },
    CursorStart {
        session: CursorSessionId,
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
    ClaudeTurn {
        session: SessionId,
        prompt: Uuid,
        activity: ClaudeTurnActivity,
    },
    CodexTurn {
        session: SessionId,
        turn: TurnId,
        activity: CodexTurnActivity,
    },
    Subagent {
        session: SessionId,
        event: subagent_report::Event,
    },
}

impl Event {
    pub(crate) fn parse(value: &Value) -> Option<Self> {
        let fields = value.as_object()?;
        let engine = ReportedEngine::parse(fields.get("engine")?.as_str()?)?;
        let id = fields.get("session_id")?.as_str()?;
        let name = fields.get("type")?.as_str()?;
        let ReportedEngine::Core(engine) = engine else {
            if name != "start" || fields.len() != 4 {
                return None;
            }
            let source = Source::parse(fields.get("source")?.as_str()?)?;
            if engine != ReportedEngine::Muse && source != Source::Startup {
                return None;
            }
            return match engine {
                ReportedEngine::Copilot => Some(Self::CopilotStart {
                    session: CopilotSessionId::parse(id)?,
                }),
                ReportedEngine::Agy => Some(Self::AgyStart {
                    session: AgySessionId::parse(id)?,
                }),
                ReportedEngine::Muse => Some(Self::MuseStart {
                    session: MuseSessionId::parse(id)?,
                    source,
                }),
                ReportedEngine::Grok => Some(Self::GrokStart {
                    session: GrokSessionId::parse(id)?,
                }),
                ReportedEngine::Cursor => Some(Self::CursorStart {
                    session: CursorSessionId::parse(id)?,
                }),
                ReportedEngine::Core(_) => None,
            };
        };
        let session = SessionId::parse(id)?;
        match name {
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
            "claude_turn" if engine == Engine::Claude && fields.len() == 5 => {
                Some(Self::ClaudeTurn {
                    session,
                    prompt: crate::pane_invocation::parse_id(fields.get("prompt_id")?.as_str()?)?,
                    activity: ClaudeTurnActivity::parse(fields.get("activity")?.as_str()?)?,
                })
            }
            "codex_turn" if engine == Engine::Codex && fields.len() == 5 => Some(Self::CodexTurn {
                session,
                turn: TurnId::parse(fields.get("turn_id")?.as_str()?)?,
                activity: CodexTurnActivity::parse(fields.get("activity")?.as_str()?)?,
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
            Self::CopilotStart { session } => json!({
                "type":"start", "engine":"copilot",
                "session_id":session.as_str(), "source":"startup",
            }),
            Self::AgyStart { session } => json!({
                "type":"start", "engine":"agy", "session_id":session.as_str(), "source":"startup",
            }),
            Self::MuseStart { session, source } => json!({
                "type":"start", "engine":"muse", "session_id":session.as_str(), "source":source.as_str(),
            }),
            Self::GrokStart { session } => {
                json!({ "type":"start", "engine":"grok", "session_id":session.as_str(), "source":"startup" })
            }
            Self::CursorStart { session } => {
                json!({ "type":"start", "engine":"cursor", "session_id":session.as_str(), "source":"startup" })
            }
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
            Self::ClaudeTurn {
                session,
                prompt,
                activity,
            } => json!({
                "type":"claude_turn", "engine":"claude", "session_id":session.as_str(),
                "prompt_id":prompt.to_string(), "activity":activity.as_str(),
            }),
            Self::CodexTurn {
                session,
                turn,
                activity,
            } => json!({
                "type":"codex_turn", "engine":"codex", "session_id":session.as_str(),
                "turn_id":turn.as_str(), "activity":activity.as_str(),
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
        engine: ReportedEngine,
        session: SessionId,
        source: Source,
    },
    Ended,
}

impl State {
    fn matches(&self, engine: ReportedEngine, session: &SessionId) -> bool {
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
                    engine: ReportedEngine::Core(engine),
                    session,
                    source,
                };
            }
            Event::CopilotStart { session } => {
                *self = Self::Reported {
                    engine: ReportedEngine::Copilot,
                    session: session.0,
                    source: Source::Startup,
                };
            }
            Event::AgyStart { session } => {
                *self = Self::Reported {
                    engine: ReportedEngine::Agy,
                    session: session.0,
                    source: Source::Startup,
                };
            }
            Event::MuseStart { session, source } => {
                *self = Self::Reported {
                    engine: ReportedEngine::Muse,
                    session: session.0,
                    source,
                };
            }
            Event::GrokStart { session } => {
                *self = Self::Reported {
                    engine: ReportedEngine::Grok,
                    session: session.0,
                    source: Source::Startup,
                }
            }
            Event::CursorStart { session } => {
                *self = Self::Reported {
                    engine: ReportedEngine::Cursor,
                    session: session.0,
                    source: Source::Startup,
                }
            }
            Event::End { engine, session } => {
                if self.matches(ReportedEngine::Core(engine), &session) {
                    *self = Self::Ended;
                }
            }
            Event::InputActivity { .. }
            | Event::ClaudeTurn { .. }
            | Event::CodexTurn { .. }
            | Event::Subagent { .. } => {}
        }
    }
}

/// An input-waiting observation belongs to the pane run that owns its reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitingGeneration(u64);

#[derive(Default)]
pub struct Reports {
    parent: State,
    children: Arc<Mutex<subagent_report::Tracker>>,
    waiting_since: Option<Instant>,
    codex_turn: Option<(TurnId, CodexTurnActivity)>,
    codex_seen: BTreeSet<TurnId>,
    waiting_generation: u64,
}

#[derive(Clone)]
pub struct ChildUsageProof {
    children: Weak<Mutex<subagent_report::Tracker>>,
    id: subagent_report::Id,
    started_at: u64,
    running: bool,
}
impl ChildUsageProof {
    pub fn publish<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        let children = self.children.upgrade()?;
        let children = children.lock().ok()?;
        let current = children.started_at(&self.id);
        if (self.running && current != Some(Some(self.started_at)))
            || (!self.running && !children.stopped_matches(&self.id, self.started_at))
        {
            return None;
        }
        Some(effect())
    }
}

impl Reports {
    pub fn changes_parent(&self, event: &Event) -> bool {
        match event {
            Event::Start {
                engine, session, ..
            } => !self.parent.matches(ReportedEngine::Core(*engine), session),
            Event::CopilotStart { session } => {
                !self.parent.matches(ReportedEngine::Copilot, &session.0)
            }
            Event::AgyStart { session } => !self.parent.matches(ReportedEngine::Agy, &session.0),
            Event::MuseStart { session, .. } => {
                !self.parent.matches(ReportedEngine::Muse, &session.0)
            }
            Event::GrokStart { session } => !self.parent.matches(ReportedEngine::Grok, &session.0),
            Event::CursorStart { session } => {
                !self.parent.matches(ReportedEngine::Cursor, &session.0)
            }
            Event::End { engine, session } => {
                self.parent.matches(ReportedEngine::Core(*engine), session)
            }
            Event::InputActivity { .. }
            | Event::ClaudeTurn { .. }
            | Event::CodexTurn { .. }
            | Event::Subagent { .. } => false,
        }
    }

    /// Attach a verified argv-derived resume without accepting it from the wire.
    /// Internal verified AGY argv evidence, never decoded from the hook wire.
    pub fn apply_agy_resume(&mut self, session: AgySessionId) -> bool {
        let changed = self.apply(Event::AgyStart { session });
        if let State::Reported {
            engine: ReportedEngine::Agy,
            source,
            ..
        } = &mut self.parent
        {
            *source = Source::Resume;
        }
        changed
    }

    pub fn apply_grok_resume(&mut self, session: GrokSessionId) -> bool {
        let changed = self.apply(Event::GrokStart { session });
        if let State::Reported {
            engine: ReportedEngine::Grok,
            source,
            ..
        } = &mut self.parent
        {
            *source = Source::Resume;
        }
        changed
    }
    pub fn apply_cursor_resume(&mut self, session: CursorSessionId) -> bool {
        let changed = self.apply(Event::CursorStart { session });
        if let State::Reported {
            engine: ReportedEngine::Cursor,
            source,
            ..
        } = &mut self.parent
        {
            *source = Source::Resume;
        }
        changed
    }

    pub fn apply_copilot_resume(&mut self, session: CopilotSessionId) -> bool {
        let changed = self.apply(Event::CopilotStart { session });
        if let State::Reported {
            engine: ReportedEngine::Copilot,
            source,
            ..
        } = &mut self.parent
        {
            *source = Source::Resume;
        }
        changed
    }

    pub fn apply(&mut self, event: Event) -> bool {
        self.apply_at(event, None)
    }

    /// Apply a report using the server's actual receive time, if available.
    pub fn apply_at(&mut self, event: Event, received_at_ms: Option<u64>) -> bool {
        if self.changes_parent(&event) {
            self.children = Arc::new(Mutex::new(subagent_report::Tracker::default()));
            self.codex_seen.clear();
            self.codex_turn = None;
            self.clear_input_waiting();
        }
        match event {
            Event::Subagent { session, event } => {
                if !self
                    .parent
                    .matches(ReportedEngine::Core(Engine::Claude), &session)
                {
                    return false;
                }
                if let Ok(mut children) = self.children.lock() {
                    children.apply_at(event, received_at_ms);
                }
            }
            Event::InputActivity {
                engine,
                session,
                state,
            } => {
                if !self.parent.matches(ReportedEngine::Core(engine), &session) {
                    return false;
                }
                match state {
                    InputActivity::Waiting if engine == Engine::Claude => {
                        return self.mark_waiting();
                    }
                    InputActivity::Waiting => return false,
                    InputActivity::Resumed => {
                        self.clear_input_waiting();
                        if engine == Engine::Codex {
                            self.codex_turn = None;
                        }
                    }
                }
            }
            Event::ClaudeTurn {
                session, activity, ..
            } => {
                if !self
                    .parent
                    .matches(ReportedEngine::Core(Engine::Claude), &session)
                {
                    return false;
                }
                if activity == ClaudeTurnActivity::Submitted {
                    self.clear_input_waiting();
                }
            }
            Event::CodexTurn {
                session,
                turn,
                activity,
            } => {
                if !self
                    .parent
                    .matches(ReportedEngine::Core(Engine::Codex), &session)
                {
                    return false;
                }
                if activity == CodexTurnActivity::Submitted {
                    if self.codex_seen.contains(&turn) {
                        return false;
                    }
                    self.clear_input_waiting();
                    if self.codex_seen.len() == MAX_CODEX_TURNS {
                        self.codex_turn = None;
                        return true;
                    }
                    self.codex_seen.insert(turn.clone());
                    self.codex_turn = Some((turn, activity));
                    return true;
                }
                let Some((current, previous)) = &mut self.codex_turn else {
                    return false;
                };
                if current != &turn
                    || *previous == activity
                    || *previous == CodexTurnActivity::Continued
                {
                    return false;
                }
                *previous = activity;
                if activity == CodexTurnActivity::Continued {
                    self.clear_input_waiting();
                    return true;
                }
                return self.mark_waiting();
            }
            event => {
                if matches!(event, Event::Start { .. }) {
                    self.codex_turn = None;
                    self.clear_input_waiting();
                }
                self.parent.apply(event);
            }
        }
        true
    }

    fn mark_waiting(&mut self) -> bool {
        let Some(next) = self.waiting_generation.checked_add(1) else {
            return false;
        };
        self.waiting_generation = next;
        self.waiting_since = Some(Instant::now());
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
        if !matches!(
            self.parent,
            State::Reported {
                engine: ReportedEngine::Core(Engine::Claude),
                ..
            }
        ) {
            return None;
        }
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

    pub fn child_count(&self) -> Option<subagent_report::Count> {
        self.children
            .lock()
            .ok()
            .and_then(|children| children.count())
    }

    pub fn children(&self) -> subagent_report::Snapshot {
        self.children
            .lock()
            .map(|children| children.snapshot())
            .unwrap_or_else(|_| subagent_report::Tracker::default().snapshot())
    }

    /// Narrow read-only proof; its mutex is acquired only inside an existing
    /// report publication guard and never acquires Source, run or connection.
    pub fn child_usage_proof(
        &self,
        id: &subagent_report::Id,
        started_at: u64,
        running: bool,
    ) -> ChildUsageProof {
        ChildUsageProof {
            children: Arc::downgrade(&self.children),
            id: id.clone(),
            started_at,
            running,
        }
    }
    pub fn child_started_at(&self, id: &subagent_report::Id) -> Option<Option<u64>> {
        self.children.lock().ok()?.started_at(id)
    }
    pub fn child_is_active(&self, id: &subagent_report::Id) -> bool {
        self.children
            .lock()
            .is_ok_and(|children| children.contains(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn muse_session_requires_canonical_uuid_v7() {
        let id = "0191d3b6-9a39-7c48-8d9a-5f15a3d2ac00";
        assert!(MuseSessionId::parse(id).is_some());
        assert!(MuseSessionId::parse("f273b50f-f048-4947-81e0-68c86d4f239d").is_none());
        assert!(MuseSessionId::parse("0191d3b69a397c488d9a5f15a3d2ac00").is_none());
        let event = json!({"type":"start","engine":"muse","session_id":id,"source":"startup"});
        assert!(matches!(
            Event::parse(&event),
            Some(Event::MuseStart { .. })
        ));
        let mut extra = event;
        extra["other"] = json!(1);
        assert!(Event::parse(&extra).is_none());
    }
    #[test]
    fn agy_start_roundtrip_and_reject_invalid_sessions() {
        let id = "f273b50f-f048-4947-81e0-68c86d4f239d";
        let input = json!({"type":"start","engine":"agy","session_id":id,"source":"startup"});
        let event = Event::parse(&input).unwrap();
        assert!(matches!(&event, Event::AgyStart { session } if session.as_str()==id));
        assert_eq!(event.encode(), input);
        let reports = Reports::default();
        assert!(reports.changes_parent(&event));
        assert!(AgySessionId::parse("00000000-0000-0000-0000-000000000000").is_none());
        assert!(AgySessionId::parse("not-a-uuid").is_none());
    }

    #[test]
    fn claude_turn_wire_is_closed_and_submit_clears_waiting() {
        let prompt = Uuid::from_u128(1);
        let v = json!({"type":"claude_turn","engine":"claude","session_id":"s", "prompt_id":prompt.to_string(),"activity":"submitted"});
        let event = Event::parse(&v).unwrap();
        assert_eq!(event.encode(), v);
        let mut reports = Reports::default();
        reports.apply(Event::Start {
            engine: Engine::Claude,
            session: SessionId::parse("s").unwrap(),
            source: Source::Startup,
        });
        assert!(reports.apply(Event::InputActivity {
            engine: Engine::Claude,
            session: SessionId::parse("s").unwrap(),
            state: InputActivity::Waiting
        }));
        assert!(reports.apply(event));
        assert!(reports.input_waiting_candidate().is_none());
        for (key, value) in [
            ("prompt_id", json!("00000000-0000-0000-0000-000000000000")),
            ("engine", json!("codex")),
            ("activity", json!("continued")),
            ("extra", json!(true)),
        ] {
            let mut bad = v.clone();
            bad[key] = value;
            assert!(Event::parse(&bad).is_none());
        }
    }
    #[test]
    fn child_usage_publication_requires_same_live_or_absent_child() {
        let session = SessionId::parse("session").unwrap();
        let id = subagent_report::Id::parse("child").unwrap();
        let mut reports = Reports::default();
        assert!(reports.apply(Event::Start {
            engine: Engine::Claude,
            session: session.clone(),
            source: Source::Startup
        }));
        let event = |kind| Event::Subagent {
            session: session.clone(),
            event: kind,
        };
        assert!(reports.apply_at(
            event(subagent_report::Event::Start {
                id: id.clone(),
                kind: subagent_report::Kind::parse("Explore").unwrap()
            }),
            Some(100)
        ));
        let live = reports.child_usage_proof(&id, 100, true);
        assert_eq!(live.publish(|| 1), Some(1));
        assert!(reports.apply_at(
            event(subagent_report::Event::Stop { id: id.clone() }),
            Some(200)
        ));
        assert_eq!(live.publish(|| 2), None);
        let stopped = reports.child_usage_proof(&id, 100, false);
        assert_eq!(stopped.publish(|| 3), Some(3));
        assert!(reports.apply_at(
            event(subagent_report::Event::Start {
                id: id.clone(),
                kind: subagent_report::Kind::parse("Plan").unwrap()
            }),
            Some(300)
        ));
        assert_eq!(stopped.publish(|| 4), None);
        assert_eq!(live.publish(|| 5), None);
        assert!(reports.apply_at(
            event(subagent_report::Event::Stop { id: id.clone() }),
            Some(400)
        ));
        assert_eq!(stopped.publish(|| 8), None);
        assert!(reports.apply(Event::Start {
            engine: Engine::Claude,
            session: SessionId::parse("other").unwrap(),
            source: Source::Clear
        }));
        assert_eq!(live.publish(|| 6), None);
        assert_eq!(stopped.publish(|| 7), None);
    }

    #[test]
    fn copilot_start_changes_the_report_without_granting_input_waiting() {
        let text = "f273b50f-f048-4947-81e0-68c86d4f239d";
        let start = json!({"type":"start","engine":"copilot","session_id":text,"source":"startup"});
        let event = Event::parse(&start).unwrap();
        assert_eq!(event.encode(), start);
        assert!(Engine::parse("copilot").is_none());
        let mut reports = Reports::default();
        assert!(reports.changes_parent(&event));
        assert!(reports.apply(event));
        assert!(!reports.changes_parent(&Event::parse(&start).unwrap()));
        assert!(matches!(
            reports.parent(),
            State::Reported { engine: ReportedEngine::Copilot, session, source: Source::Startup }
                if session.as_str() == text
        ));
        let waiting = Event::InputActivity {
            engine: Engine::Claude,
            session: SessionId::parse(text).unwrap(),
            state: InputActivity::Waiting,
        };
        assert!(!reports.apply(waiting));
        assert!(reports.input_waiting_at(Instant::now()).is_none());
        for invalid in [
            json!({"type":"start","engine":"copilot","session_id":text,"source":"resume"}),
            json!({"type":"end","engine":"copilot","session_id":text}),
            json!({"type":"input_activity","engine":"copilot","session_id":text,"state":"waiting"}),
            json!({"type":"start","engine":"copilot","session_id":"anything","source":"startup"}),
            json!({"type":"start","engine":"copilot","session_id":text,"source":"startup","cwd":"/tmp"}),
        ] {
            assert!(Event::parse(&invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn codex_stop_requires_current_turn_and_does_not_rearm_consumed_waiting() {
        use CodexTurnActivity::{Continued, Stopped, Submitted};
        let session = SessionId::parse("codex-thread").unwrap();
        let report = |turn: &str, activity| Event::CodexTurn {
            session: session.clone(),
            turn: TurnId::parse(turn).unwrap(),
            activity,
        };
        let mut state = Reports::default();
        assert!(state.apply(Event::Start {
            engine: Engine::Codex,
            session: session.clone(),
            source: Source::Startup
        }));
        assert!(!state.apply(report("first", Stopped)));
        assert!(state.apply(report("first", Submitted)));
        assert!(!state.apply(report("old", Stopped)));
        assert!(state.apply(report("first", Stopped)));
        let initial = state.input_waiting_candidate().unwrap();
        assert!(state.input_waiting_at(Instant::now()).is_none());
        state.clear_input_waiting();
        assert!(!state.apply(report("first", Stopped)));

        assert!(state.apply(report("second", Submitted)));
        assert!(!state.apply(report("first", Submitted)));
        assert!(!state.apply(report("first", Stopped)));
        assert!(state.input_waiting_candidate().is_none());
        assert!(state.apply(report("second", Stopped)));
        assert_ne!(state.input_waiting_candidate(), Some(initial));
        assert!(state.apply(report("second", Continued)));
        assert!(state.input_waiting_candidate().is_none());
        assert!(!state.apply(report("second", Stopped)));
        assert!(state.apply(report("third", Submitted)));
        assert!(state.apply(report("third", Stopped)));
        assert!(state.input_waiting_candidate().is_some());

        assert!(state.apply(Event::Start {
            engine: Engine::Codex,
            session: session.clone(),
            source: Source::Resume
        }));
        assert!(!state.apply(report("first", Submitted)));
        assert!(state.input_waiting_candidate().is_none());
    }

    #[test]
    fn overflowing_codex_turn_history_keeps_old_turns_ineligible() {
        use CodexTurnActivity::{Stopped, Submitted};
        let session = SessionId::parse("codex-thread").unwrap();
        let report = |turn: &str, activity| Event::CodexTurn {
            session: session.clone(),
            turn: TurnId::parse(turn).unwrap(),
            activity,
        };
        let mut state = Reports::default();
        assert!(state.apply(Event::Start {
            engine: Engine::Codex,
            session: session.clone(),
            source: Source::Startup
        }));
        for n in 0..MAX_CODEX_TURNS {
            assert!(state.apply(report(&n.to_string(), Submitted)));
        }
        let last = (MAX_CODEX_TURNS - 1).to_string();
        assert!(state.apply(report(&last, Stopped)));
        assert!(state.input_waiting_candidate().is_some());
        assert!(state.apply(report("overflow", Submitted)));
        assert!(!state.apply(report("overflow", Stopped)));
        assert!(!state.apply(report("0", Submitted)));
        assert!(!state.apply(report("0", Stopped)));
        assert!(state.input_waiting_candidate().is_none());
        assert_eq!(state.codex_seen.len(), MAX_CODEX_TURNS);
    }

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
        assert!(reports.apply_at(start("p1"), Some(100)));
        assert_eq!(reports.children().agents[0].started_at_ms, Some(100));
        assert!(reports.apply(launch("p1", Engine::Claude, Source::Resume)));
        assert_eq!(reports.children().count, Some(1));
        assert_eq!(reports.children().agents[0].started_at_ms, Some(100));
        assert!(reports.apply_at(start("p1"), Some(200)));
        assert_eq!(reports.children().agents[0].started_at_ms, Some(100));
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
        assert!(reports.apply_at(start("p2"), Some(300)));
        assert_eq!(reports.children().agents[0].started_at_ms, Some(300));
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
            State::Reported { engine: ReportedEngine::Core(Engine::Claude), session, source: Source::Clear } if session == &new()
        ));
        state.apply(Event::Start {
            engine: claude,
            session: new(),
            source: Source::Resume,
        });
        assert!(matches!(
            &state,
            State::Reported { engine: ReportedEngine::Core(Engine::Claude), session, source: Source::Resume }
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
            State::Reported { engine: ReportedEngine::Core(Engine::Codex), session, source: Source::Resume }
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

#[cfg(test)]
mod copilot_resume_tests {
    use super::*;
    #[test]
    fn internal_resume_is_replaced_by_hook_startup_without_wire_extension() {
        let id = "11111111-1111-4111-8111-111111111111";
        let mut reports = Reports::default();
        reports.apply_copilot_resume(CopilotSessionId::parse(id).unwrap());
        assert!(matches!(
            reports.parent(),
            State::Reported {
                engine: ReportedEngine::Copilot,
                source: Source::Resume,
                ..
            }
        ));
        reports.apply(Event::CopilotStart {
            session: CopilotSessionId::parse(id).unwrap(),
        });
        assert!(matches!(
            reports.parent(),
            State::Reported {
                engine: ReportedEngine::Copilot,
                source: Source::Startup,
                ..
            }
        ));
        assert!(CopilotSessionId::parse("00000000-0000-0000-0000-000000000000").is_none());
        assert!(CopilotSessionId::parse("11111111-1111-7111-8111-111111111111").is_some());
    }
}

#[cfg(test)]
mod agy_resume_tests {
    use super::*;
    #[test]
    fn internal_resume_then_hook() {
        let id = "11111111-1111-4111-8111-111111111111";
        let mut report = Reports::default();
        report.apply_agy_resume(AgySessionId::parse(id).unwrap());
        assert!(matches!(
            report.parent(),
            State::Reported {
                engine: ReportedEngine::Agy,
                source: Source::Resume,
                ..
            }
        ));
        report.apply(Event::AgyStart {
            session: AgySessionId::parse(id).unwrap(),
        });
        assert!(matches!(
            report.parent(),
            State::Reported {
                engine: ReportedEngine::Agy,
                source: Source::Startup,
                ..
            }
        ));
        assert!(AgySessionId::parse("00000000-0000-0000-0000-000000000000").is_none());
    }
}

#[cfg(test)]
mod new_source_tests {
    use super::*;
    #[test]
    fn grok_and_cursor_use_canonical_non_nil_uuid_and_closed_start() {
        let id = "12345678-1234-4234-8234-123456789abc";
        for engine in [ReportedEngine::Grok, ReportedEngine::Cursor] {
            assert!(engine.parse_session(id).is_some());
            assert!(
                engine
                    .parse_session("00000000-0000-0000-0000-000000000000")
                    .is_none()
            );
            assert!(
                engine
                    .parse_session("12345678123442348234123456789abc")
                    .is_none()
            );
            let event =
                json!({"type":"start","engine":engine.as_str(),"session_id":id,"source":"startup"});
            assert!(Event::parse(&event).is_some());
            let mut invalid = event;
            invalid["source"] = json!("resume");
            assert!(Event::parse(&invalid).is_none());
        }
        assert!(ReportedEngine::parse("cursor-agent").is_none());
    }
}
