//! Bounded pane question forms, presentation and answers.
use crate::json::{self, Limits};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    fmt,
};

mod sources;
pub use sources::{AttachmentSources, ChoiceSource, Definition, Reference, ViewBody, ViewSource};

pub const FORM_BYTES: usize = 256 * 1024;
pub const OPEN_LINE_BYTES: usize = FORM_BYTES + 64;
pub const ANSWER_BYTES: usize = 48 * 1024;
pub const RESULT_LINE_BYTES: usize = ANSWER_BYTES + 1024;
pub const MEDIA_CHUNK_BYTES: usize = 512 * 1024;
pub const MEDIA_FILE_BYTES: usize = 8 * 1024 * 1024;
pub const MEDIA_COUNT: usize = 32;
pub const SUBSCRIBE_TEXT: &str = "question_subscribe_text";
pub const SUBSCRIBE_SINGLE: &str = "question_subscribe_single";
pub const TERMINAL_CHOICE_COUNT: usize = 9;
pub const DEFAULT_TIMEOUT_MS: u64 = 540_000;
const MIN_TIMEOUT_MS: u64 = 100;
const MAX_TIMEOUT_MS: u64 = 600_000;
const QUESTION_COUNT: usize = 12;
const CHOICE_COUNT: usize = 20;
const ID_BYTES: usize = 64;
const LABEL_BYTES: usize = 256;
const HELP_BYTES: usize = 1024;
const TEXT_BYTES: usize = 2048;
const EDIT_CHARACTERS: usize = 10_000;
const EDIT_ROWS: u8 = 60;
const CODE_CHARACTERS: usize = 50_000;
const LANG_BYTES: usize = 40;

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

pub struct MediaRead {
    pub question_id: uuid::Uuid,
    pub run_id: uuid::Uuid,
    pub media_id: usize,
    pub offset: usize,
}

impl MediaRead {
    pub fn parse(value: Value) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            question_id: String,
            run_id: String,
            media_id: usize,
            offset: usize,
        }

        let raw: Raw = serde_json::from_value(value).map_err(|_| Error::Invalid)?;
        if raw.media_id >= MEDIA_COUNT || raw.offset >= MEDIA_FILE_BYTES {
            return Err(Error::Invalid);
        }
        let parse = |id: &str| crate::pane_invocation::parse_id(id).ok_or(Error::Invalid);
        Ok(Self {
            question_id: parse(&raw.question_id)?,
            run_id: parse(&raw.run_id)?,
            media_id: raw.media_id,
            offset: raw.offset,
        })
    }
}

fn limits(bytes: usize) -> Limits {
    Limits {
        input_bytes: bytes,
        output_bytes: bytes,
        max_depth: 8,
        max_nodes: 2048,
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

type Conditions = BTreeMap<String, Vec<String>>;

fn conditions<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Conditions>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Candidates {
        One(String),
        Many(Vec<String>),
    }

    let raw = BTreeMap::<String, Candidates>::deserialize(d)?;
    Ok(Some(
        raw.into_iter()
            .map(|(id, values)| {
                let values = match values {
                    Candidates::One(value) => vec![value],
                    Candidates::Many(values) => values,
                };
                (id, values)
            })
            .collect(),
    ))
}

#[derive(Serialize)]
#[serde(transparent)]
pub struct Form(RawForm);

pub struct TerminalSingleChoice<'a> {
    pub title: &'a str,
    pub intro: Option<&'a str>,
    pub question_id: &'a str,
    pub label: &'a str,
    pub help: Option<&'a str>,
    choices: &'a [Choice],
}

pub struct TerminalChoiceOption<'a> {
    pub value: &'a str,
    pub label: &'a str,
}

impl<'a> TerminalSingleChoice<'a> {
    pub fn choices(&self) -> impl ExactSizeIterator<Item = TerminalChoiceOption<'a>> + 'a {
        self.choices.iter().map(|choice| TerminalChoiceOption {
            value: &choice.value,
            label: &choice.label,
        })
    }
}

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
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    comments: Option<bool>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    note: Option<bool>,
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
    comment: Option<bool>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    allow_other: Option<bool>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    options: Option<Vec<Choice>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    text: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    rows: Option<Rows>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    mono: Option<bool>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    default: Option<DefaultChoice>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    row_label: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pick_label: Option<String>,
    #[serde(
        default,
        deserialize_with = "conditions",
        skip_serializing_if = "Option::is_none"
    )]
    show_if: Option<Conditions>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    preview: Option<Preview>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    thumb: Option<u16>,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum Rows {
    Lines(u8),
    Table(Vec<Row>),
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum DefaultChoice {
    One(String),
    Order(Vec<String>),
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Row {
    value: String,
    label: String,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    default: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    value: String,
    label: String,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    code: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    lang: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    group: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Preview {
    Inline,
    Side,
}

#[derive(Debug, Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Single,
    Multi,
    Text,
    Edit,
    Rank,
    Table,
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

fn edit_text(value: &str) -> bool {
    value.chars().count() <= EDIT_CHARACTERS && text(value, EDIT_CHARACTERS * 4, true)
}

impl Question {
    fn valid(&self) -> bool {
        if !identifier(&self.id) || !label(&self.label) || !help(&self.help) {
            return false;
        }
        let pick = matches!(self.kind, Kind::Single | Kind::Multi);
        if self.kind != Kind::Edit && (self.text.is_some() || self.mono.is_some())
            || self.kind != Kind::Table && (self.row_label.is_some() || self.pick_label.is_some())
            || !matches!(self.kind, Kind::Edit | Kind::Table) && self.rows.is_some()
            || self.kind == Kind::Edit && self.default.is_some()
            || self.kind == Kind::Text && self.comment == Some(true)
            || !pick && self.allow_other.is_some()
            || !pick && (self.preview.is_some() || self.thumb.is_some())
            || self
                .thumb
                .is_some_and(|height| !(20..=2000).contains(&height))
        {
            return false;
        }
        match self.kind {
            Kind::Text => {
                self.options.is_none()
                    && self.default.as_ref().is_none_or(
                        |v| matches!(v, DefaultChoice::One(value) if text(value, TEXT_BYTES, true)),
                    )
            }
            Kind::Edit => self.options.is_none()
                && self.text.as_deref().is_none_or(edit_text)
                && self.rows.as_ref().is_none_or(
                    |rows| matches!(rows, Rows::Lines(lines) if (1..=EDIT_ROWS).contains(lines)),
                ),
            Kind::Single | Kind::Multi | Kind::Rank | Kind::Table => self.valid_choices(),
        }
    }

    fn valid_choices(&self) -> bool {
        let Some(choices) = &self.options else {
            return false;
        };
        let pick = matches!(self.kind, Kind::Single | Kind::Multi);
        let mut ids = HashSet::new();
        if !(1..=CHOICE_COUNT).contains(&choices.len())
            || !choices.iter().all(|choice| {
                identifier(&choice.value)
                    && label(&choice.label)
                    && (pick || choice.code.is_none() && choice.lang.is_none())
                    && (self.kind != Kind::Rank || choice.group.is_none())
                    && choice
                        .code
                        .as_ref()
                        .is_none_or(|code| code.chars().count() <= CODE_CHARACTERS)
                    && choice
                        .lang
                        .as_deref()
                        .is_none_or(|lang| text(lang, LANG_BYTES, false))
                    && choice.group.as_deref().is_none_or(label)
                    && ids.insert(choice.value.as_str())
            })
        {
            return false;
        }
        match self.kind {
            Kind::Single => self.default.as_ref().is_none_or(|v| matches!(v, DefaultChoice::One(value) if self.contains(value))),
            Kind::Multi => self.default.as_ref().is_none_or(|v| matches!(v, DefaultChoice::Order(values) if values.len() <= CHOICE_COUNT && self.distinct_choices(values))),
            Kind::Rank => self.default.as_ref().is_none_or(
                |value| matches!(value, DefaultChoice::Order(values) if self.permutation(values)),
            ),
            Kind::Table => {
                let Some(Rows::Table(rows)) = &self.rows else {
                    return false;
                };
                let mut row_ids = HashSet::new();
                (1..=CHOICE_COUNT).contains(&rows.len())
                    && rows.iter().all(|row| {
                        identifier(&row.value)
                            && label(&row.label)
                            && row_ids.insert(row.value.as_str())
                            && row.default.as_deref().is_none_or(|value| ids.contains(value))
                    })
                    && self.default.as_ref().is_none_or(
                        |value| matches!(value, DefaultChoice::One(value) if ids.contains(value.as_str())),
                    )
                    && self.row_label.as_deref().is_none_or(label)
                    && self.pick_label.as_deref().is_none_or(label)
            }
            _ => true,
        }
    }

    fn contains(&self, value: &str) -> bool {
        self.options
            .as_ref()
            .is_some_and(|choices| choices.iter().any(|option| option.value == value))
    }

    fn distinct_choices(&self, values: &[String]) -> bool {
        let mut unique = HashSet::new();
        values
            .iter()
            .all(|value| self.contains(value) && unique.insert(value.as_str()))
    }

    fn permutation(&self, values: &[String]) -> bool {
        self.options
            .as_ref()
            .is_some_and(|options| values.len() == options.len() && self.distinct_choices(values))
    }

    fn accepts(&self, answer: Option<&Answer>) -> bool {
        let Some(answer) = answer else {
            return !self.required && !matches!(self.kind, Kind::Edit | Kind::Rank | Kind::Table);
        };
        match (self.kind, answer) {
            (Kind::Single, Answer::Text(value)) => self.contains(value),
            (Kind::Multi, Answer::List(values)) => {
                (!self.required || !values.is_empty())
                    && values.len() <= CHOICE_COUNT
                    && self.distinct_choices(values)
            }
            (Kind::Text, Answer::Text(value)) => {
                text(value, TEXT_BYTES, true) && (!self.required || !value.trim().is_empty())
            }
            (Kind::Edit, Answer::Text(value)) => {
                edit_text(value) && (!self.required || !value.trim().is_empty())
            }
            (Kind::Rank, Answer::List(values)) => self.permutation(values),
            (Kind::Table, Answer::Table(values)) => {
                matches!(&self.rows, Some(Rows::Table(rows)) if
                    values.len() == rows.len()
                    && rows.iter().all(|row| values.get(&row.value).is_some_and(|value| self.contains(value)))
                )
            }
            _ => false,
        }
    }

    fn visible(&self, seen: &BTreeMap<String, Vec<String>>) -> bool {
        self.show_if.as_ref().is_none_or(|conditions| {
            conditions.iter().all(|(id, candidates)| {
                seen.get(id).is_some_and(|values| {
                    candidates
                        .iter()
                        .any(|candidate| values.contains(candidate))
                })
            })
        })
    }
}

/// Read-only view of a validated question and its choices.
pub struct QuestionRef<'a> {
    question: &'a Question,
    comments: bool,
}
impl<'a> QuestionRef<'a> {
    pub fn id(&self) -> &'a str {
        &self.question.id
    }
    pub fn label(&self) -> &'a str {
        &self.question.label
    }
    pub fn help(&self) -> Option<&'a str> {
        self.question.help.as_deref()
    }
    pub fn kind(&self) -> Kind {
        self.question.kind
    }
    pub fn required(&self) -> bool {
        self.question.required
    }
    pub fn row_label(&self) -> Option<&'a str> {
        self.question.row_label.as_deref()
    }
    pub fn pick_label(&self) -> Option<&'a str> {
        self.question.pick_label.as_deref()
    }
    pub fn edit_rows(&self) -> Option<u8> {
        match &self.question.rows {
            Some(Rows::Lines(rows)) => Some(*rows),
            _ => None,
        }
    }
    pub fn mono(&self) -> bool {
        self.question.mono.unwrap_or(false)
    }
    pub fn allow_other(&self) -> bool {
        self.question.allow_other.unwrap_or(false)
    }
    pub fn comment(&self) -> bool {
        self.question.kind != Kind::Text && self.question.comment.unwrap_or(self.comments)
    }
    pub fn options(&self) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        self.question
            .options
            .iter()
            .flatten()
            .map(|c| (c.value.as_str(), c.label.as_str()))
    }
    pub fn rows(&self) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        let rows = match &self.question.rows {
            Some(Rows::Table(rows)) => rows.as_slice(),
            _ => &[],
        };
        rows.iter().map(|r| (r.value.as_str(), r.label.as_str()))
    }
}

impl Form {
    pub fn title(&self) -> &str {
        &self.0.title
    }
    pub fn intro(&self) -> Option<&str> {
        self.0.intro.as_deref()
    }
    pub fn note(&self) -> bool {
        self.0.note.unwrap_or(false)
    }
    pub fn questions(&self) -> impl ExactSizeIterator<Item = QuestionRef<'_>> {
        self.0.questions.iter().map(|question| QuestionRef {
            question,
            comments: self.0.comments.unwrap_or(false),
        })
    }
    /// A form requires Full when any data needed for presentation is non-textual.
    pub fn is_terminal_text(&self) -> bool {
        self.0.questions.iter().all(|q| {
            q.preview.is_none()
                && q.thumb.is_none()
                && q.options
                    .iter()
                    .flatten()
                    .all(|c| c.code.is_none() && c.lang.is_none() && c.group.is_none())
        })
    }
    pub fn initial_submission(&self) -> Submission {
        let mut result = Submission::default();
        for q in &self.0.questions {
            let answer = match q.kind {
                Kind::Single => match &q.default {
                    Some(DefaultChoice::One(v)) => Some(Answer::Text(v.clone())),
                    _ => None,
                },
                Kind::Multi => Some(Answer::List(match &q.default {
                    Some(DefaultChoice::Order(v)) => v.clone(),
                    _ => vec![],
                })),
                Kind::Text => Some(Answer::Text(match &q.default {
                    Some(DefaultChoice::One(v)) => v.clone(),
                    _ => String::new(),
                })),
                Kind::Edit => Some(Answer::Text(q.text.clone().unwrap_or_default())),
                Kind::Rank => Some(Answer::List(match &q.default {
                    Some(DefaultChoice::Order(v)) => v.clone(),
                    _ => q
                        .options
                        .as_ref()
                        .unwrap()
                        .iter()
                        .map(|c| c.value.clone())
                        .collect(),
                })),
                Kind::Table => {
                    let Some(Rows::Table(rows)) = &q.rows else {
                        unreachable!()
                    };
                    let default = match &q.default {
                        Some(DefaultChoice::One(v)) => v,
                        _ => &q.options.as_ref().unwrap()[0].value,
                    };
                    Some(Answer::Table(
                        rows.iter()
                            .map(|row| {
                                (
                                    row.value.clone(),
                                    row.default.as_ref().unwrap_or(default).clone(),
                                )
                            })
                            .collect(),
                    ))
                }
            };
            if let Some(answer) = answer {
                result.answers.0.insert(q.id.clone(), answer);
            }
        }
        result
    }
    /// Resolve visibility from a draft in definition order; hidden answers do not influence later questions.
    pub fn visible_ids(&self, submission: &Submission) -> Vec<&str> {
        let mut seen = BTreeMap::new();
        let mut visible = Vec::new();
        for q in &self.0.questions {
            if !q.visible(&seen) {
                continue;
            }
            visible.push(q.id.as_str());
            let mut values = match submission.answers.0.get(&q.id) {
                Some(Answer::Text(v)) if q.kind == Kind::Text && v.is_empty() => vec![],
                Some(Answer::Text(v)) if q.kind == Kind::Edit => vec![v.trim_end().to_owned()],
                Some(Answer::Text(v)) => vec![v.clone()],
                Some(Answer::List(v)) => v.clone(),
                _ => vec![],
            };
            if let Some(v) = submission.other.get(&q.id)
                && !v.trim().is_empty()
            {
                values.push(v.trim().to_owned());
            }
            if !values.is_empty() {
                seen.insert(q.id.clone(), values);
            }
        }
        visible
    }
    pub fn parse(data: &[u8]) -> Result<Self> {
        Self::new(decode(data, FORM_BYTES)?)
    }

    fn new(raw: RawForm) -> Result<Self> {
        let form = Self(raw);
        form.check()?;
        Ok(form)
    }

    /// The simple terminal screen can present only one required plain-text choice.
    pub fn is_terminal_single_choice(&self) -> bool {
        self.terminal_single_choice().is_some()
    }

    pub fn terminal_single_choice(&self) -> Option<TerminalSingleChoice<'_>> {
        let [question] = self.0.questions.as_slice() else {
            return None;
        };
        let choices = question.options.as_deref()?;
        if question.kind != Kind::Single
            || !question.required
            || question.show_if.is_some()
            || question.preview.is_some()
            || question.thumb.is_some()
            || question.default.is_some()
            || question.allow_other == Some(true)
            || question.comment.unwrap_or(self.0.comments.unwrap_or(false))
            || self.0.note == Some(true)
            || !(1..=TERMINAL_CHOICE_COUNT).contains(&choices.len())
            || choices.iter().any(|choice| {
                choice.code.is_some() || choice.lang.is_some() || choice.group.is_some()
            })
        {
            return None;
        }
        Some(TerminalSingleChoice {
            title: &self.0.title,
            intro: self.0.intro.as_deref(),
            question_id: &question.id,
            label: &question.label,
            help: question.help.as_deref(),
            choices,
        })
    }

    fn check(&self) -> Result<()> {
        let RawForm {
            title,
            intro,
            questions,
            ..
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
        if questions.iter().any(|question| {
            question.show_if.as_ref().is_some_and(|conditions| {
                conditions
                    .iter()
                    .any(|(id, candidates)| !ids.contains(id.as_str()) || candidates.is_empty())
            })
        }) {
            return Err(Error::Invalid);
        }
        encode(self, FORM_BYTES)?;
        Ok(())
    }

    /// Validate and canonicalize a complete submission before it is delivered.
    pub fn submission_outcome(&self, mut submission: Submission) -> Result<Outcome> {
        self.check_submission(&submission)?;
        for value in submission
            .other
            .values_mut()
            .chain(submission.comments.values_mut())
        {
            *value = value.trim().to_owned();
        }
        if let Some(note) = &mut submission.note {
            *note = note.trim().to_owned();
        }
        for question in &self.0.questions {
            if question.kind == Kind::Edit
                && let Some(Answer::Text(value)) = submission.answers.0.get_mut(&question.id)
            {
                value.truncate(value.trim_end().len());
            }
            if question.kind == Kind::Multi
                && submission.other.contains_key(&question.id)
                && matches!(submission.answers.0.get(&question.id), Some(Answer::List(values)) if values.is_empty())
            {
                submission.answers.0.remove(&question.id);
            }
        }
        let edited = self.edited_ids(&submission.answers);
        let outcome = Outcome::Answered {
            answers: submission.answers,
            other: submission.other,
            comments: submission.comments,
            note: submission.note,
            edited,
        };
        outcome.encode()?;
        Ok(outcome)
    }

    pub fn answers(&self, value: Value) -> Result<Answers> {
        let answers: Answers = serde_json::from_value(value).map_err(|_| Error::Invalid)?;
        let Outcome::Answered { answers, .. } = self.submission_outcome(Submission {
            answers,
            ..Default::default()
        })?
        else {
            unreachable!()
        };
        Ok(answers)
    }

    pub fn check_answers(&self, answers: &Answers) -> Result<()> {
        self.check_submission(&Submission {
            answers: answers.clone(),
            ..Default::default()
        })
    }

    pub fn check_submission(&self, submission: &Submission) -> Result<()> {
        submission.check_size()?;
        let questions = &self.0.questions;
        let expected = |id: &str| questions.iter().any(|question| question.id == id);
        if submission
            .answers
            .0
            .keys()
            .chain(submission.other.keys())
            .chain(submission.comments.keys())
            .any(|id| !expected(id))
            || submission
                .note
                .as_ref()
                .is_some_and(|v| self.0.note != Some(true) || !supplement(v))
        {
            return Err(Error::Invalid);
        }
        let mut seen = BTreeMap::new();
        for question in questions {
            let answer = submission.answers.0.get(&question.id);
            let other = submission.other.get(&question.id);
            let comment = submission.comments.get(&question.id);
            if !question.visible(&seen) {
                if answer.is_some() || other.is_some() || comment.is_some() {
                    return Err(Error::Invalid);
                }
                continue;
            }
            if other.is_some_and(|value| {
                question.allow_other != Some(true)
                    || !supplement(value)
                    || question.contains(value.trim())
            }) || comment.is_some_and(|value| {
                question.kind == Kind::Text
                    || !question.comment.unwrap_or(self.0.comments.unwrap_or(false))
                    || !supplement(value)
            }) {
                return Err(Error::Invalid);
            }
            let accepted = if other.is_some() {
                match (question.kind, answer) {
                    (Kind::Single, None) => true,
                    (Kind::Multi, None) => true,
                    (Kind::Multi, Some(Answer::List(values))) => {
                        values.len() <= CHOICE_COUNT && question.distinct_choices(values)
                    }
                    _ => false,
                }
            } else {
                question.accepts(answer)
            };
            if !accepted {
                return Err(Error::Invalid);
            }
            let mut values = match answer {
                Some(Answer::Text(value)) if question.kind == Kind::Text && value.is_empty() => {
                    vec![]
                }
                Some(Answer::Text(value)) if question.kind == Kind::Edit => {
                    vec![value.trim_end().to_owned()]
                }
                Some(Answer::Text(value)) => vec![value.clone()],
                Some(Answer::List(values)) => values.clone(),
                _ => vec![],
            };
            if let Some(value) = other {
                values.push(value.trim().to_owned());
            }
            if !values.is_empty() {
                seen.insert(question.id.clone(), values);
            }
        }
        Ok(())
    }

    pub fn answer_outcome(&self, value: Value) -> Result<Outcome> {
        let answers = serde_json::from_value(value).map_err(|_| Error::Invalid)?;
        self.submission_outcome(Submission {
            answers,
            ..Default::default()
        })
    }

    pub fn check_outcome(&self, outcome: &Outcome) -> Result<()> {
        if let Outcome::Answered {
            answers,
            other,
            comments,
            note,
            edited,
        } = outcome
        {
            let submission = Submission {
                answers: answers.clone(),
                other: other.clone(),
                comments: comments.clone(),
                note: note.clone(),
            };
            self.check_submission(&submission)?;
            if *edited != self.edited_ids(answers)
                || other.values().chain(comments.values()).chain(note.iter()).any(|v| v.trim() != v)
                || self.0.questions.iter().any(|q| q.kind == Kind::Multi && other.contains_key(&q.id)
                    && matches!(answers.0.get(&q.id), Some(Answer::List(values)) if values.is_empty()))
                || self.0.questions.iter().any(|question| question.kind == Kind::Edit && matches!(answers.0.get(&question.id), Some(Answer::Text(value)) if value.trim_end().len() != value.len()))
            { return Err(Error::Invalid); }
        }
        outcome.encode()?;
        Ok(())
    }

    fn edited_ids(&self, answers: &Answers) -> Vec<String> {
        self.0
            .questions
            .iter()
            .filter(|question| {
                question.kind == Kind::Edit
                    && matches!(answers.0.get(&question.id), Some(Answer::Text(value))
                        if value != question.text.as_deref().unwrap_or_default().trim_end())
            })
            .map(|question| question.id.clone())
            .collect()
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Answers(pub BTreeMap<String, Answer>);

#[derive(Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Answer {
    Text(String),
    List(Vec<String>),
    Table(BTreeMap<String, String>),
}

fn supplement(value: &str) -> bool {
    text(value, TEXT_BYTES, true) && !value.trim().is_empty()
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
    pub answers: Answers,
    #[serde(
        default,
        deserialize_with = "present_map",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub other: BTreeMap<String, String>,
    #[serde(
        default,
        deserialize_with = "present_map",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub comments: BTreeMap<String, String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub note: Option<String>,
}
fn present_map<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<BTreeMap<String, String>, D::Error> {
    BTreeMap::deserialize(d)
}
impl Submission {
    fn check_size(&self) -> Result<()> {
        // Discount the outer object's `{"answers":` and final `}` so the existing
        // answers-only limit stays exactly the same.
        let encoded = encode(self, ANSWER_BYTES + 12)?;
        if encoded.len() - 12 > ANSWER_BYTES {
            return Err(Error::Limit);
        }
        Ok(())
    }
}

pub struct Open {
    timeout_ms: u64,
    definition: Definition,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOpen {
    timeout_ms: u64,
    form: Value,
}

pub fn valid_timeout(millis: u64) -> bool {
    (MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&millis)
}

impl Open {
    pub fn new(timeout_ms: u64, form: Form) -> Result<Self> {
        Self::with_definition(timeout_ms, Definition::from_form(form))
    }

    pub fn with_definition(timeout_ms: u64, definition: Definition) -> Result<Self> {
        valid_timeout(timeout_ms)
            .then_some(Self {
                timeout_ms,
                definition,
            })
            .ok_or(Error::Invalid)
    }

    pub fn parse(line: &[u8]) -> Result<Self> {
        let request: RawOpen = decode_line(line, OPEN_LINE_BYTES)?;
        Self::with_definition(request.timeout_ms, Definition::from_value(request.form)?)
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        let form = self.definition.source_value()?;
        line(
            &serde_json::json!({"timeout_ms": self.timeout_ms, "form": form}),
            OPEN_LINE_BYTES,
        )
    }

    pub fn into_parts(self) -> (u64, Form, AttachmentSources) {
        let (form, sources) = self.definition.into_parts();
        (self.timeout_ms, form, sources)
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
    Answered {
        answers: Answers,
        #[serde(
            default,
            deserialize_with = "present_map",
            skip_serializing_if = "BTreeMap::is_empty"
        )]
        other: BTreeMap<String, String>,
        #[serde(
            default,
            deserialize_with = "present_map",
            skip_serializing_if = "BTreeMap::is_empty"
        )]
        comments: BTreeMap<String, String>,
        #[serde(
            default,
            deserialize_with = "present",
            skip_serializing_if = "Option::is_none"
        )]
        note: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        edited: Vec<String>,
    },
    Cancelled {
        reason: Cancellation,
    },
    Timeout {},
    Unavailable {
        reason: Unavailable,
    },
}

impl Outcome {
    pub fn parse(line: &[u8]) -> Result<Self> {
        let result: Self = decode_line(line, RESULT_LINE_BYTES)?;
        result.check_boundaries()?;
        Ok(result)
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        self.check_boundaries()?;
        line(self, RESULT_LINE_BYTES)
    }

    fn check_boundaries(&self) -> Result<()> {
        if let Self::Answered {
            answers,
            other,
            comments,
            note,
            edited,
        } = self
        {
            Submission {
                answers: answers.clone(),
                other: other.clone(),
                comments: comments.clone(),
                note: note.clone(),
            }
            .check_size()?;
            let mut ids = HashSet::new();
            if edited.len() > QUESTION_COUNT
                || edited
                    .iter()
                    .any(|id| !identifier(id) || !answers.0.contains_key(id) || !ids.insert(id))
            {
                return Err(Error::Invalid);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
