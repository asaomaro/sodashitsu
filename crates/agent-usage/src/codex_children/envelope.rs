//! Constant-space syntax/envelope verifier for oversized, irrelevant Codex lines.
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Context {
    Root,
    Payload,
    Item,
    Other,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Object,
    Array,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    KeyOrEnd,
    Key,
    Colon,
    Value,
    ValueOrEnd,
    CommaOrEnd,
}
#[derive(Clone)]
struct Frame {
    kind: Kind,
    phase: Phase,
    context: Context,
    key: String,
    seen: HashSet<String>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Idle,
    String,
    Scalar,
}

#[derive(Clone)]
pub(crate) struct Envelope {
    stack: Vec<Frame>,
    mode: Mode,
    token: Vec<u8>,
    capture: bool,
    key: bool,
    escaped: bool,
    unicode: u8,
    bytes: usize,
    started: bool,
    ended: bool,
    bad: bool,
    root: Option<String>,
    payload: Option<String>,
    item: Option<String>,
    turn: bool,
    turn_oversized: bool,
    timestamp: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    utf8: [u8; 4],
    utf8_len: usize,
    utf8_need: usize,
}
impl Default for Envelope {
    fn default() -> Self {
        Self {
            stack: Vec::new(),
            mode: Mode::Idle,
            token: Vec::new(),
            capture: false,
            key: false,
            escaped: false,
            unicode: 0,
            bytes: 0,
            started: false,
            ended: false,
            bad: false,
            root: None,
            payload: None,
            item: None,
            turn: false,
            turn_oversized: false,
            timestamp: None,
            model: None,
            effort: None,
            utf8: [0; 4],
            utf8_len: 0,
            utf8_need: 0,
        }
    }
}
impl Envelope {
    pub(crate) fn for_turn() -> Self {
        Self {
            turn: true,
            ..Self::default()
        }
    }
    pub(crate) fn record_type(&self) -> Option<&str> {
        self.root.as_deref()
    }
    pub(crate) fn turn_metadata(&self) -> (Option<&str>, Option<&str>, Option<&str>) {
        (
            self.timestamp.as_deref(),
            self.model.as_deref(),
            self.effort.as_deref(),
        )
    }
    pub fn irrelevant(&self) -> bool {
        !self.bad
            && match self.root.as_deref() {
                Some("response_item" | "compacted") => true,
                Some("event_msg") => match self.payload.as_deref() {
                    Some("user_message" | "agent_message" | "token_count") => true,
                    Some("item_completed") => matches!(
                        self.item.as_deref(),
                        Some(
                            "Extension"
                                | "AgentMessage"
                                | "UserMessage"
                                | "CommandExecution"
                                | "Reasoning"
                                | "ImageView"
                                | "FileChange"
                                | "McpToolCall"
                                | "ContextCompaction"
                        )
                    ),
                    _ => false,
                },
                _ => false,
            }
    }
    fn utf8(&mut self, b: u8) -> bool {
        if self.utf8_need == 0 {
            if b < 128 {
                return true;
            }
            self.utf8_need = match b {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => return false,
            };
            self.utf8[0] = b;
            self.utf8_len = 1;
            return true;
        }
        if !(0x80..=0xbf).contains(&b) {
            return false;
        }
        self.utf8[self.utf8_len] = b;
        self.utf8_len += 1;
        if self.utf8_len == self.utf8_need {
            let valid = std::str::from_utf8(&self.utf8[..self.utf8_len]).is_ok();
            self.utf8_len = 0;
            self.utf8_need = 0;
            return valid;
        }
        true
    }
    fn important(&self, frame: Option<&Frame>) -> bool {
        frame.is_some_and(|f| {
            f.key == "type"
                && if self.turn {
                    f.context == Context::Root
                } else {
                    f.context != Context::Other
                }
        })
    }
    fn done(&mut self) {
        if let Some(f) = self.stack.last_mut() {
            f.phase = Phase::CommaOrEnd;
        } else {
            self.ended = true;
        }
    }
    fn string(&mut self, key: bool, capture: bool) {
        self.mode = Mode::String;
        self.key = key;
        self.capture = capture;
        self.token.clear();
        if capture {
            self.token.push(b'"');
        }
    }
    fn end_string(&mut self) {
        self.mode = Mode::Idle;
        if self.key {
            let key = if self.capture {
                match serde_json::from_slice::<String>(&self.token) {
                    Ok(v) => v,
                    Err(_) => {
                        self.bad = true;
                        return;
                    }
                }
            } else {
                String::new()
            };
            let Some(f) = self.stack.last_mut() else {
                self.bad = true;
                return;
            };
            if f.context != Context::Other && (f.seen.len() >= 128 || !f.seen.insert(key.clone())) {
                self.bad = true;
                return;
            }
            f.key = key;
            f.phase = Phase::Colon;
        } else {
            if self.capture {
                let Some(f) = self.stack.last() else {
                    self.bad = true;
                    return;
                };
                if f.key == "type" && self.bytes > 4096 {
                    self.bad = true;
                    return;
                }
                let Ok(value) = serde_json::from_slice::<String>(&self.token) else {
                    self.bad = true;
                    return;
                };
                if self.turn {
                    match (f.context, f.key.as_str()) {
                        (Context::Root, "timestamp") => self.timestamp = Some(value.clone()),
                        (Context::Payload, "model") => self.model = Some(value.clone()),
                        (Context::Payload, "effort") => self.effort = Some(value.clone()),
                        _ => {}
                    }
                }
                if f.key == "type" {
                    match f.context {
                        Context::Root => self.root = Some(value),
                        Context::Payload => self.payload = Some(value),
                        Context::Item => self.item = Some(value),
                        Context::Other => {}
                    }
                }
            }
            self.done();
        }
        self.token.clear();
    }
    fn end_scalar(&mut self) {
        let valid = scalar(&self.token);
        if !valid {
            self.bad = true;
        }
        self.mode = Mode::Idle;
        self.token.clear();
        self.done();
    }
    fn close(&mut self, kind: Kind) {
        if self.stack.last().is_none_or(|f| f.kind != kind) {
            self.bad = true;
            return;
        }
        self.stack.pop();
        self.done();
    }
    pub fn feed(&mut self, bytes: &[u8]) -> bool {
        for &b in bytes {
            if self.bad || !self.utf8(b) {
                self.bad = true;
                return false;
            }
            self.bytes += 1;
            if self.mode == Mode::String {
                if self.capture {
                    if self.token.len() >= 768 {
                        let candidate = self.turn
                            && !self.key
                            && self.stack.last().is_some_and(|f| {
                                f.context == Context::Payload
                                    && matches!(f.key.as_str(), "model" | "effort")
                            });
                        if candidate {
                            self.turn_oversized = true;
                            self.capture = false;
                            self.token.clear();
                        } else {
                            self.bad = true;
                            return false;
                        }
                    }
                    if self.capture {
                        self.token.push(b);
                    }
                }
                if self.unicode > 0 {
                    if !b.is_ascii_hexdigit() {
                        self.bad = true;
                    } else {
                        self.unicode -= 1;
                    }
                    continue;
                }
                if self.escaped {
                    self.escaped = false;
                    if b == b'u' {
                        self.unicode = 4;
                    } else if !b"\"\\/bfnrt".contains(&b) {
                        self.bad = true;
                    }
                    continue;
                }
                if b < 32 {
                    self.bad = true;
                    continue;
                }
                if b == b'\\' {
                    self.escaped = true;
                    continue;
                }
                if b == b'"' {
                    self.end_string();
                }
                continue;
            }
            if self.mode == Mode::Scalar {
                if !matches!(b, b' ' | b'\t' | b'\r' | b',' | b'}' | b']') {
                    if self.token.len() >= 64 {
                        self.bad = true;
                    } else {
                        self.token.push(b);
                    }
                    continue;
                }
                self.end_scalar();
                if self.bad {
                    return false;
                }
            }
            if matches!(b, b' ' | b'\t' | b'\r') {
                continue;
            }
            if self.ended {
                self.bad = true;
                continue;
            }
            if let Some(f) = self.stack.last() {
                if f.kind == Kind::Object && matches!(f.phase, Phase::KeyOrEnd | Phase::Key) {
                    if b == b'}' && f.phase == Phase::KeyOrEnd {
                        self.close(Kind::Object);
                        continue;
                    }
                    if b != b'"' {
                        self.bad = true;
                        continue;
                    }
                    let capture = f.context != Context::Other;
                    self.string(true, capture);
                    continue;
                }
                if f.phase == Phase::Colon {
                    if b != b':' {
                        self.bad = true;
                    } else {
                        self.stack.last_mut().unwrap().phase = Phase::Value;
                    }
                    continue;
                }
                if f.phase == Phase::CommaOrEnd {
                    if b == if f.kind == Kind::Object { b'}' } else { b']' } {
                        let kind = f.kind;
                        self.close(kind);
                        continue;
                    }
                    if b != b',' {
                        self.bad = true;
                        continue;
                    }
                    let kind = f.kind;
                    self.stack.last_mut().unwrap().phase = if kind == Kind::Object {
                        Phase::Key
                    } else {
                        Phase::Value
                    };
                    continue;
                }
                if f.kind == Kind::Array && f.phase == Phase::ValueOrEnd && b == b']' {
                    self.close(Kind::Array);
                    continue;
                }
            } else if self.started || b != b'{' {
                self.bad = true;
                continue;
            }
            if b == b'{' || b == b'[' {
                if self.stack.len() >= 64 || self.important(self.stack.last()) {
                    self.bad = true;
                    continue;
                }
                let context = match self.stack.last() {
                    None => Context::Root,
                    Some(f)
                        if f.kind == Kind::Object
                            && f.context == Context::Root
                            && f.key == "payload"
                            && b == b'{' =>
                    {
                        Context::Payload
                    }
                    Some(f)
                        if f.kind == Kind::Object
                            && f.context == Context::Payload
                            && f.key == "item"
                            && b == b'{' =>
                    {
                        Context::Item
                    }
                    _ => Context::Other,
                };
                let kind = if b == b'{' { Kind::Object } else { Kind::Array };
                self.started = true;
                self.stack.push(Frame {
                    kind,
                    phase: if kind == Kind::Object {
                        Phase::KeyOrEnd
                    } else {
                        Phase::ValueOrEnd
                    },
                    context,
                    key: String::new(),
                    seen: HashSet::new(),
                });
                continue;
            }
            if b == b'"' {
                let capture = self.important(self.stack.last())
                    || self.turn
                        && self.stack.last().is_some_and(|f| {
                            (f.context == Context::Root && f.key == "timestamp")
                                || (f.context == Context::Payload
                                    && (self.root.is_none()
                                        || self.root.as_deref() == Some("turn_context"))
                                    && matches!(f.key.as_str(), "model" | "effort"))
                        });
                self.string(false, capture);
                continue;
            }
            if self.important(self.stack.last()) {
                self.bad = true;
                continue;
            }
            self.mode = Mode::Scalar;
            self.token.clear();
            self.token.push(b);
        }
        !self.bad
    }
    pub(crate) fn finish_syntax(&mut self) -> bool {
        if self.mode == Mode::Scalar {
            self.end_scalar();
        }
        !self.bad
            && self.utf8_need == 0
            && self.ended
            && self.stack.is_empty()
            && self.mode == Mode::Idle
            && !(self.turn && self.root.as_deref() == Some("turn_context") && self.turn_oversized)
    }
    pub fn finish(&mut self) -> bool {
        self.finish_syntax() && self.irrelevant()
    }
}

fn scalar(input: &[u8]) -> bool {
    if input == b"true" || input == b"false" || input == b"null" {
        return true;
    }
    let mut i = usize::from(input.first() == Some(&b'-'));
    if input.get(i) == Some(&b'0') {
        i += 1;
    } else if input.get(i).is_some_and(|b| (b'1'..=b'9').contains(b)) {
        i += 1;
        while input.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
    } else {
        return false;
    }
    if input.get(i) == Some(&b'.') {
        i += 1;
        let start = i;
        while input.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    if matches!(input.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(input.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let start = i;
        while input.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    i == input.len()
}
