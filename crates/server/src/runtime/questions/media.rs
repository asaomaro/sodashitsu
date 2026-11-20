//! Prepares bounded, immutable media on the originating server.
mod budget;
mod format;
mod local;
mod remote;

use self::budget::{QuestionBudget, Reservation, ServerBudget};
use self::format::Format;
use super::{Error, Result, SocketSlot};
use serde::Serialize;
use sodashitsu_persist::{
    Kind,
    operation::{Context, OperationPool, Outcome},
};
use sodashitsu_protocol::pane_question::{
    AttachmentSources, MEDIA_CHUNK_BYTES, MEDIA_COUNT, Reference, ViewBody,
};
use std::{path::Path, sync::Arc};
use tokio::time::Instant;

#[derive(Default)]
pub(in crate::runtime) struct Workers {
    pool: OperationPool,
    budget: ServerBudget,
    remote: remote::Fetcher,
}

pub(in crate::runtime) struct Media {
    body: Vec<u8>,
    format: Format,
    _reservation: Reservation,
}

impl Media {
    fn metadata(&self) -> Metadata {
        Metadata {
            mime: self.format.mime(),
            bytes: self.body.len(),
        }
    }

    pub(in crate::runtime) fn total(&self) -> usize {
        self.body.len()
    }

    pub(in crate::runtime) fn slice(&self, offset: usize) -> Option<&[u8]> {
        if offset == 0 && self.body.is_empty() {
            return Some(&[]);
        }
        (offset < self.body.len())
            .then(|| &self.body[offset..self.body.len().min(offset + MEDIA_CHUNK_BYTES)])
    }
}

#[derive(Serialize)]
struct Metadata {
    mime: &'static str,
    bytes: usize,
}

#[derive(Default, Serialize)]
pub(in crate::runtime) struct Presentation {
    choices: Vec<Choice>,
    views: Vec<View>,
    media: Vec<Metadata>,
    warnings: usize,
}

#[derive(Serialize)]
struct Choice {
    question: String,
    choice: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    image: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    audio: Option<usize>,
}

#[derive(Serialize)]
struct View {
    title: String,
    media: usize,
}

#[derive(Default)]
pub(in crate::runtime) struct Prepared {
    presentation: Presentation,
    media: Vec<Arc<Media>>,
}

#[derive(PartialEq, Eq)]
enum Key {
    Data { image: bool, input: String },
    Https(String),
    File { format: Format, path: String },
    Inline(usize),
}

impl Prepared {
    fn retain(&mut self, medium: Media) -> usize {
        let id = self.media.len();
        self.presentation.media.push(medium.metadata());
        self.media.push(Arc::new(medium));
        id
    }

    pub(super) fn into_parts(self) -> (Arc<Presentation>, Vec<Arc<Media>>) {
        (Arc::new(self.presentation), self.media)
    }
}

impl Workers {
    #[cfg(test)]
    pub(in crate::runtime) fn available_bytes(&self) -> usize {
        self.budget.available()
    }

    pub(in crate::runtime) async fn prepare(
        &self,
        input: AttachmentSources,
        deadline: Instant,
        slot: Arc<SocketSlot>,
    ) -> Result<Prepared> {
        if input.is_empty() {
            return Ok(Prepared::default());
        }
        let mut job = Preparation {
            workers: self,
            budget: self.budget.question(),
            deadline,
            slot,
            prepared: Prepared::default(),
            keys: Vec::new(),
        };
        for source in input.choices {
            let image = job.choice(source.image, true).await?;
            let audio = job.choice(source.audio, false).await?;
            if image.is_some() || audio.is_some() {
                job.prepared.presentation.choices.push(Choice {
                    question: source.question,
                    choice: source.choice,
                    image,
                    audio,
                });
            }
        }
        for (index, source) in input.views.into_iter().enumerate() {
            let title = source.title.unwrap_or_else(|| view_title(&source.body));
            let media = match source.body {
                ViewBody::File(path) => {
                    let format = local::view_format(&path, source.raw);
                    job.load(Key::File { format, path }, None).await?
                }
                ViewBody::Text(text) => job.load(Key::Inline(index), Some(text)).await?,
            };
            job.prepared.presentation.views.push(View {
                title,
                media: media.ok_or(Error::Internal)?,
            });
        }
        Ok(job.prepared)
    }

    async fn blocking<T: Send + 'static>(
        &self,
        deadline: Instant,
        slot: Arc<SocketSlot>,
        job: impl FnOnce(&Context) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Error::Closed);
        }
        let operation = self
            .pool
            .start(remaining, move |context| {
                let _hold = slot;
                Ok(job(context))
            })
            .map_err(|error| match error.kind {
                Kind::PoolFull => Error::Busy,
                _ => Error::Internal,
            })?;
        match operation.wait().await {
            Outcome::Finished(result) => result.map_err(|_| Error::Internal)?,
            Outcome::TimedOut(_) | Outcome::Cancelled(_) => Err(Error::Closed),
            Outcome::CommitInProgress(_) => Err(Error::Internal),
        }
    }
}

struct Preparation<'a> {
    workers: &'a Workers,
    budget: QuestionBudget,
    deadline: Instant,
    slot: Arc<SocketSlot>,
    prepared: Prepared,
    keys: Vec<(Key, Option<usize>)>,
}

impl Preparation<'_> {
    async fn choice(&mut self, input: Option<Reference>, image: bool) -> Result<Option<usize>> {
        let Some(reference) = input else {
            return Ok(None);
        };
        let key = match reference {
            Reference::File(path) => Key::File {
                format: local::choice_format(&path, image)?,
                path,
            },
            Reference::Data(input) => Key::Data { image, input },
            Reference::Https(input) => Key::Https(input),
        };
        self.load(key, None).await
    }

    async fn load(&mut self, key: Key, inline: Option<String>) -> Result<Option<usize>> {
        if Instant::now() >= self.deadline {
            return Err(Error::Closed);
        }
        if let Some((_, media)) = self.keys.iter().find(|(previous, _)| *previous == key) {
            return Ok(*media);
        }
        if self.keys.len() >= MEDIA_COUNT {
            return Err(Error::InvalidInput);
        }
        let budget = self.budget.clone();
        let medium = match &key {
            Key::Data { input, image } => Some(local::data(input, *image, &budget)?),
            Key::Https(input) => {
                self.workers
                    .remote
                    .image(
                        input,
                        self.deadline,
                        budget,
                        self.workers,
                        self.slot.clone(),
                    )
                    .await?
            }
            Key::File { path, format } => {
                let path = path.to_owned();
                let format = *format;
                Some(
                    self.workers
                        .blocking(self.deadline, self.slot.clone(), move |context| {
                            local::file(&path, format, budget, context, || {})
                        })
                        .await?,
                )
            }
            Key::Inline(_) => Some(local::text(inline.ok_or(Error::Internal)?, &budget)?),
        };
        if medium.is_none() {
            self.prepared.presentation.warnings += 1;
        }
        let id = medium.map(|medium| self.prepared.retain(medium));
        self.keys.push((key, id));
        Ok(id)
    }
}

fn view_title(body: &ViewBody) -> String {
    match body {
        ViewBody::Text(_) => "テキスト".into(),
        ViewBody::File(path) => Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| {
                !name.trim().is_empty() && name.len() <= 256 && !name.chars().any(char::is_control)
            })
            .unwrap_or("成果物")
            .into(),
    }
}

#[cfg(test)]
mod tests;
