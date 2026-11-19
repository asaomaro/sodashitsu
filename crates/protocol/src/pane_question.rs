//! Bounded, text-only questions and their answers.
use crate::json::{self, Limits};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    fmt,
};

pub const FORM_BYTES: usize = 16 * 1024;
pub const OPEN_LINE_BYTES: usize = FORM_BYTES + 64;
pub const ANSWER_BYTES: usize = 8 * 1024;
pub const RESULT_LINE_BYTES: usize = ANSWER_BYTES + 128;
pub const DEFAULT_TIMEOUT_MS: u64 = 540_000;
const MIN_TIMEOUT_MS: u64 = 100;
const MAX_TIMEOUT_MS: u64 = 600_000;
const QUESTION_COUNT: usize = 12;
const CHOICE_COUNT: usize = 20;
const ID_BYTES: usize = 64;
const LABEL_BYTES: usize = 256;
const HELP_BYTES: usize = 1024;
const TEXT_BYTES: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid pane question",
            Self::Limit => "pane question exceeds size limit",
        })
    }
}

impl std::error::Error for Error {}

type Result<T> = std::result::Result<T, Error>;

fn limits(bytes: usize) -> Limits {
    Limits {
        input_bytes: bytes,
        output_bytes: bytes,
        max_depth: 8,
        max_nodes: 1500,
    }
}

fn boundary(error: json::Error) -> Error {
    match error {
        json::Error::InputLimit
        | json::Error::OutputLimit
        | json::Error::DepthLimit
        | json::Error::NodeLimit
        | json::Error::Allocation => Error::Limit,
        _ => Error::Invalid,
    }
}

fn decode<T: serde::de::DeserializeOwned>(data: &[u8], bytes: usize) -> Result<T> {
    serde_json::from_value(json::parse(data, limits(bytes)).map_err(boundary)?)
        .map_err(|_| Error::Invalid)
}

fn encode<T: Serialize>(value: &T, bytes: usize) -> Result<String> {
    let value = serde_json::to_value(value).map_err(|_| Error::Invalid)?;
    json::encode(&value, limits(bytes)).map_err(boundary)
}

fn line<T: Serialize>(value: &T, bytes: usize) -> Result<Vec<u8>> {
    let mut encoded = encode(value, bytes - 1)?.into_bytes();
    encoded.push(b'\n');
    Ok(encoded)
}

fn decode_line<T: serde::de::DeserializeOwned>(data: &[u8], bytes: usize) -> Result<T> {
    let body = data.strip_suffix(b"\n").ok_or(Error::Invalid)?;
    if body.contains(&b'\n') {
        return Err(Error::Invalid);
    }
    decode(body, bytes - 1)
}

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

#[derive(Serialize)]
#[serde(transparent)]
pub struct Form(RawForm);

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RawForm {
    title: String,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    intro: Option<String>,
    questions: Vec<Question>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Question {
    id: String,
    label: String,
    #[serde(rename = "type")]
    kind: Kind,
    required: bool,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    help: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    options: Option<Vec<Choice>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    value: String,
    label: String,
}

#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Single,
    Multi,
    Text,
}

fn identifier(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= ID_BYTES
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn text(text: &str, limit: usize, multiline: bool) -> bool {
    text.len() <= limit
        && text
            .chars()
            .all(|c| !c.is_control() || multiline && matches!(c, '\n' | '\t'))
}

fn label(value: &str) -> bool {
    text(value, LABEL_BYTES, false) && !value.trim().is_empty()
}

fn help(value: &Option<String>) -> bool {
    value
        .as_deref()
        .is_none_or(|value| text(value, HELP_BYTES, true))
}

impl Question {
    fn valid(&self) -> bool {
        if !identifier(&self.id) || !label(&self.label) || !help(&self.help) {
            return false;
        }
        match (self.kind, &self.options) {
            (Kind::Text, None) => true,
            (Kind::Single | Kind::Multi, Some(choices))
                if (1..=CHOICE_COUNT).contains(&choices.len()) =>
            {
                let mut ids = HashSet::new();
                choices.iter().all(|choice| {
                    identifier(&choice.value)
                        && label(&choice.label)
                        && ids.insert(choice.value.as_str())
                })
            }
            _ => false,
        }
    }

    fn accepts(&self, answer: Option<&Answer>) -> bool {
        let Some(answer) = answer else {
            return !self.required;
        };
        let contains = |value: &str| {
            self.options
                .as_ref()
                .is_some_and(|choices| choices.iter().any(|option| option.value == value))
        };
        match (self.kind, answer) {
            (Kind::Single, Answer::Text(value)) => contains(value),
            (Kind::Multi, Answer::List(values)) => {
                let mut unique = HashSet::new();
                (!self.required || !values.is_empty())
                    && values.len() <= CHOICE_COUNT
                    && values
                        .iter()
                        .all(|value| contains(value) && unique.insert(value.as_str()))
            }
            (Kind::Text, Answer::Text(value)) => {
                text(value, TEXT_BYTES, true) && (!self.required || !value.trim().is_empty())
            }
            _ => false,
        }
    }
}

impl Form {
    pub fn parse(data: &[u8]) -> Result<Self> {
        Self::new(decode(data, FORM_BYTES)?)
    }

    fn new(raw: RawForm) -> Result<Self> {
        let form = Self(raw);
        form.check()?;
        Ok(form)
    }

    fn check(&self) -> Result<()> {
        let RawForm {
            title,
            intro,
            questions,
        } = &self.0;
        if !label(title) || !help(intro) || !(1..=QUESTION_COUNT).contains(&questions.len()) {
            return Err(Error::Invalid);
        }
        let mut ids = HashSet::new();
        if questions
            .iter()
            .any(|question| !question.valid() || !ids.insert(question.id.as_str()))
        {
            return Err(Error::Invalid);
        }
        encode(self, FORM_BYTES)?;
        Ok(())
    }

    pub fn answers(&self, value: Value) -> Result<Answers> {
        let answers: Answers = serde_json::from_value(value).map_err(|_| Error::Invalid)?;
        self.check_answers(&answers)?;
        Ok(answers)
    }

    pub fn check_answers(&self, answers: &Answers) -> Result<()> {
        let questions = &self.0.questions;
        let expected = |id: &str| questions.iter().any(|question| question.id == id);
        if answers.0.keys().any(|id| !expected(id))
            || questions
                .iter()
                .any(|question| !question.accepts(answers.0.get(&question.id)))
        {
            return Err(Error::Invalid);
        }
        answers.check_size()
    }
}

#[derive(Deserialize, Serialize)]
#[serde(transparent)]
pub struct Answers(BTreeMap<String, Answer>);

impl Answers {
    fn check_size(&self) -> Result<()> {
        encode(self, ANSWER_BYTES).map(|_| ())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum Answer {
    Text(String),
    List(Vec<String>),
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
pub struct Open {
    timeout_ms: u64,
    form: Form,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOpen {
    timeout_ms: u64,
    form: RawForm,
}

pub fn valid_timeout(millis: u64) -> bool {
    (MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&millis)
}

impl Open {
    pub fn new(timeout_ms: u64, form: Form) -> Result<Self> {
        valid_timeout(timeout_ms)
            .then_some(Self { timeout_ms, form })
            .ok_or(Error::Invalid)
    }

    pub fn parse(line: &[u8]) -> Result<Self> {
        let request: RawOpen = decode_line(line, OPEN_LINE_BYTES)?;
        Self::new(request.timeout_ms, Form::new(request.form)?)
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        line(self, OPEN_LINE_BYTES)
    }

    pub fn into_parts(self) -> (u64, Form) {
        (self.timeout_ms, self.form)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cancellation {
    PaneEnded,
    ScreenCancelled,
    ServerStopping,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Unavailable {
    NoScreen,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Outcome {
    Answered { answers: Answers },
    Cancelled { reason: Cancellation },
    Timeout {},
    Unavailable { reason: Unavailable },
}

impl Outcome {
    pub fn parse(line: &[u8]) -> Result<Self> {
        let result: Self = decode_line(line, RESULT_LINE_BYTES)?;
        result.check_answer_size()?;
        Ok(result)
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        self.check_answer_size()?;
        line(self, RESULT_LINE_BYTES)
    }

    fn check_answer_size(&self) -> Result<()> {
        if let Self::Answered { answers } = self {
            answers.check_size()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
