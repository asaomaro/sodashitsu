//! Author-supplied reference names stay separate from the browser form.
use super::{Error, FORM_BYTES, Form, RawForm, Result, boundary, json, label, limits, present};
use serde::Deserialize;
use serde_json::Value;

const REFERENCE_BYTES: usize = 4096;
const VIEW_COUNT: usize = 8;

pub struct Definition {
    form: Form,
    sources: AttachmentSources,
}

#[derive(Default)]
pub struct AttachmentSources {
    pub choices: Vec<ChoiceSource>,
    pub views: Vec<ViewSource>,
}

impl AttachmentSources {
    pub fn is_empty(&self) -> bool {
        self.choices.is_empty() && self.views.is_empty()
    }
}

pub struct ChoiceSource {
    pub question: String,
    pub choice: String,
    pub image: Option<Reference>,
    pub audio: Option<Reference>,
}

pub enum Reference {
    File(String),
    Data(String),
    Https(String),
}

pub struct ViewSource {
    pub title: Option<String>,
    pub raw: bool,
    pub body: ViewBody,
}

pub enum ViewBody {
    File(String),
    Text(String),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ViewInput {
    Path(String),
    File(FileInput),
    Text(TextInput),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileInput {
    file: String,
    #[serde(default, deserialize_with = "present")]
    title: Option<String>,
    #[serde(default)]
    raw: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TextInput {
    text: String,
    #[serde(default, deserialize_with = "present")]
    title: Option<String>,
    #[serde(default)]
    raw: bool,
}

impl Definition {
    pub fn parse(input: &[u8]) -> Result<Self> {
        Self::from_value(json::parse(input, limits(FORM_BYTES)).map_err(boundary)?)
    }

    fn from_value(mut value: Value) -> Result<Self> {
        let raw = value.as_object_mut().ok_or(Error::Invalid)?;
        let views = raw
            .remove("view")
            .map(views)
            .transpose()?
            .unwrap_or_default();
        let questions = raw
            .get_mut("questions")
            .and_then(Value::as_array_mut)
            .ok_or(Error::Invalid)?;
        let mut choices = Vec::new();
        for question in questions {
            let question = question.as_object_mut().ok_or(Error::Invalid)?;
            if !matches!(
                question.get("type").and_then(Value::as_str),
                Some("single" | "multi")
            ) {
                continue;
            }
            let id = question
                .get("id")
                .and_then(Value::as_str)
                .ok_or(Error::Invalid)?
                .to_owned();
            let options = question
                .get_mut("options")
                .and_then(Value::as_array_mut)
                .ok_or(Error::Invalid)?;
            for option in options {
                let raw = option.as_object_mut().ok_or(Error::Invalid)?;
                let image = raw
                    .remove("image")
                    .map(|value| reference(value, true))
                    .transpose()?;
                let audio = raw
                    .remove("audio")
                    .map(|value| reference(value, false))
                    .transpose()?;
                if image.is_some() || audio.is_some() {
                    let choice = raw
                        .get("value")
                        .and_then(Value::as_str)
                        .ok_or(Error::Invalid)?;
                    choices.push(ChoiceSource {
                        question: id.clone(),
                        choice: choice.to_owned(),
                        image,
                        audio,
                    });
                }
            }
        }
        let raw: RawForm = serde_json::from_value(value).map_err(|_| Error::Invalid)?;
        Ok(Self {
            form: Form::new(raw)?,
            sources: AttachmentSources { choices, views },
        })
    }

    pub fn into_parts(self) -> (Form, AttachmentSources) {
        (self.form, self.sources)
    }
}

fn scheme(value: &str) -> Option<&str> {
    let (scheme, _) = value.split_once(':')?;
    (scheme
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphabetic)
        && scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.')))
    .then_some(scheme)
}

fn path(value: String) -> Result<String> {
    if value.len() > REFERENCE_BYTES {
        return Err(Error::Limit);
    }
    if value.is_empty()
        || value.contains('\0')
        || scheme(&value).is_some()
        || matches!(value.as_bytes(), [b'/' | b'\\', b'/' | b'\\', ..])
    {
        return Err(Error::Invalid);
    }
    Ok(value)
}

fn reference(value: Value, image: bool) -> Result<Reference> {
    let Value::String(value) = value else {
        return Err(Error::Invalid);
    };
    match scheme(&value) {
        Some("data") if !value.contains('\0') => Ok(Reference::Data(value)),
        Some(name) if name.eq_ignore_ascii_case("https") && image => {
            if value.len() > REFERENCE_BYTES {
                return Err(Error::Limit);
            }
            if value.contains('\0') || !value[name.len()..].starts_with("://") {
                return Err(Error::Invalid);
            }
            Ok(Reference::Https(value))
        }
        _ => path(value).map(Reference::File),
    }
}

fn views(value: Value) -> Result<Vec<ViewSource>> {
    let values = match value {
        Value::Array(values) if (1..=VIEW_COUNT).contains(&values.len()) => values,
        Value::Array(values) if values.len() > VIEW_COUNT => return Err(Error::Limit),
        Value::Array(_) => return Err(Error::Invalid),
        single => vec![single],
    };
    values.into_iter().map(view).collect()
}

fn view(value: Value) -> Result<ViewSource> {
    let input: ViewInput = serde_json::from_value(value).map_err(|_| Error::Invalid)?;
    let (title, raw, body) = match input {
        ViewInput::Path(file) => (None, false, ViewBody::File(path(file)?)),
        ViewInput::File(FileInput { file, title, raw }) => {
            (title, raw, ViewBody::File(path(file)?))
        }
        ViewInput::Text(TextInput { text, title, raw }) => (title, raw, ViewBody::Text(text)),
    };
    if title.as_deref().is_some_and(|title| !label(title)) {
        return Err(Error::Invalid);
    }
    Ok(ViewSource { title, raw, body })
}
