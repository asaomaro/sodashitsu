//! Change-driven question feed on the tab's existing management connection.
use super::{Error, REPLY_TIME, decode, json};
use serde::Deserialize;
use serde_json::{Value, value::RawValue};
use sodashitsu_protocol::{
    pane_invocation::parse_id,
    pane_question::{Form, SUBSCRIBE_SINGLE, TerminalSingleChoice},
};
use std::sync::Arc;
use tokio::time::Instant;
use uuid::Uuid;

pub(super) const CHANGED: &str = "questions_changed";
const MAX_VISIBLE: usize = 8;

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Summary {
    #[serde(deserialize_with = "id")]
    id: Uuid,
    origin: Origin,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Origin {
    #[serde(deserialize_with = "id")]
    workspace_id: Uuid,
    #[serde(deserialize_with = "id")]
    tab_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub(crate) pane_id: Uuid,
    #[serde(deserialize_with = "id")]
    run_id: Uuid,
    pub(crate) workspace_label: String,
    pub(crate) tab_label: String,
    pub(crate) pane_label: Option<String>,
}

fn id<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<Uuid, D::Error> {
    let text = <&str>::deserialize(decoder)?;
    parse_id(text).ok_or_else(|| serde::de::Error::custom("expected canonical identifier"))
}

pub(crate) struct Question {
    summary: Summary,
    form: Form,
}

impl Question {
    pub(crate) fn id(&self) -> Uuid {
        self.summary.id
    }

    pub(crate) fn origin(&self) -> &Origin {
        &self.summary.origin
    }

    pub(crate) fn choice(&self) -> TerminalSingleChoice<'_> {
        self.form
            .terminal_single_choice()
            .expect("only classified forms become native questions")
    }
}

enum Request {
    Subscribe,
    List,
    Read(Uuid),
    Respond,
}

struct Pending {
    id: u32,
    kind: Request,
    deadline: Instant,
}

pub(super) struct Questions {
    subscribed: bool,
    dirty: bool,
    pending: Option<Pending>,
    list: Vec<Summary>,
    current: Option<Arc<Question>>,
}

impl Questions {
    pub(super) fn new() -> Self {
        Self {
            subscribed: false,
            dirty: false,
            pending: None,
            list: Vec::new(),
            current: None,
        }
    }

    pub(super) fn changed(&mut self) {
        self.dirty = true;
    }

    pub(super) fn pending(&self) -> Option<(u32, Instant)> {
        self.pending
            .as_ref()
            .map(|value| (value.id, value.deadline))
    }

    pub(super) fn can_progress(&self) -> bool {
        self.pending.is_none()
            && (!self.subscribed || self.dirty || (self.current.is_none() && !self.list.is_empty()))
    }

    pub(super) fn needs_registration(&self) -> bool {
        !self.subscribed && self.pending.is_none()
    }

    pub(super) fn progress(&mut self, id: u32) -> Option<Value> {
        if !self.can_progress() {
            return None;
        }
        let (kind, method) = if !self.subscribed {
            (Request::Subscribe, SUBSCRIBE_SINGLE)
        } else if std::mem::take(&mut self.dirty) {
            (Request::List, "question_list")
        } else {
            (Request::Read(self.list.first()?.id), "question_read")
        };
        let mut value = json!({"id":id,"method":method});
        if let Request::Read(question) = kind {
            value["params"] = json!({"id":question});
        }
        self.begin(id, kind);
        Some(value)
    }

    pub(super) fn active(&self) -> Option<Arc<Question>> {
        self.current.clone()
    }

    pub(super) fn responding(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|pending| matches!(pending.kind, Request::Respond))
    }

    pub(super) fn respond(
        &mut self,
        id: u32,
        question_id: Uuid,
        index: Option<usize>,
    ) -> Result<Option<Value>, Error> {
        if self.pending.is_some() || self.dirty {
            return Ok(None);
        }
        let Some(question) = self
            .current
            .as_ref()
            .filter(|question| question.id() == question_id)
        else {
            return Ok(None);
        };
        let mut params = json!({
            "id":question_id,
            "run_id":question.summary.origin.run_id,
            "action":"cancel"
        });
        if let Some(index) = index {
            let choice = question.choice();
            let selected = choice.choices().nth(index).ok_or(Error::Protocol)?;
            params["action"] = json!("answer");
            params["answers"] = json!({choice.question_id: selected.value});
        }
        self.begin(id, Request::Respond);
        Ok(Some(
            json!({"id":id,"method":"question_respond","params":params}),
        ))
    }

    fn begin(&mut self, id: u32, kind: Request) {
        self.pending = Some(Pending {
            id,
            kind,
            deadline: Instant::now() + REPLY_TIME,
        });
    }

    pub(super) fn reply(&mut self, result: Result<&RawValue, Error>) -> Result<(), Error> {
        let pending = self.pending.take().ok_or(Error::Protocol)?;
        if Instant::now() >= pending.deadline {
            return Err(Error::Transport);
        }
        match (pending.kind, result) {
            (Request::Subscribe | Request::List, Ok(body)) => {
                self.subscribed = true;
                self.accept_list(body)
            }
            (Request::Read(id), Ok(body)) => self.accept_question(id, body),
            (Request::Read(_) | Request::Respond, Err(Error::PaneUnavailable)) => {
                self.current = None;
                self.dirty = true;
                Ok(())
            }
            (Request::Respond, Ok(body)) => {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Accepted {
                    accepted: bool,
                }
                if !decode::<Accepted>(body.get().as_bytes())?.accepted {
                    return Err(Error::Protocol);
                }
                self.current = None;
                self.dirty = true;
                Ok(())
            }
            (_, Err(error)) => Err(error),
        }
    }

    fn accept_list(&mut self, body: &RawValue) -> Result<(), Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct List {
            questions: Vec<Summary>,
        }
        let list = decode::<List>(body.get().as_bytes())?.questions;
        if list.len() > MAX_VISIBLE
            || list
                .iter()
                .enumerate()
                .any(|(index, row)| list[..index].iter().any(|previous| previous.id == row.id))
        {
            return Err(Error::Protocol);
        }
        if self
            .current
            .as_ref()
            .is_some_and(|current| !list.contains(&current.summary))
        {
            self.current = None;
        }
        self.list = list;
        Ok(())
    }

    fn accept_question(&mut self, id: Uuid, body: &RawValue) -> Result<(), Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Read<'a> {
            question: Summary,
            #[serde(borrow)]
            form: &'a RawValue,
        }
        let read: Read<'_> = decode(body.get().as_bytes())?;
        if read.question.id != id || !self.list.contains(&read.question) {
            return Err(Error::Protocol);
        }
        let form = Form::parse(read.form.get().as_bytes()).map_err(|_| Error::Protocol)?;
        if !form.is_terminal_single_choice() {
            return Err(Error::Protocol);
        }
        if !self.dirty {
            self.current = Some(Arc::new(Question {
                summary: read.question,
                form,
            }));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q: &str = "00000000-0000-4000-8000-000000000001";
    const RUN: &str = "00000000-0000-4000-8000-000000000002";
    const OTHER: &str = "00000000-0000-4000-8000-000000000003";

    fn summary() -> Value {
        json!({
            "id":Q, "origin":{"workspace_id":OTHER,"tab_id":OTHER,"pane_id":OTHER,"run_id":RUN,
                "workspace_label":"Workspace","tab_label":"Tab","pane_label":"Pane"}
        })
    }

    fn form() -> Value {
        json!({
            "title":"Choose","questions":[{"id":"choice","label":"Choice","type":"single",
                "required":true,"options":[{"value":"one","label":"One"}]}]
        })
    }

    fn reply(feed: &mut Questions, value: Value) -> Result<(), Error> {
        let raw = serde_json::value::to_raw_value(&value).unwrap();
        feed.reply(Ok(&raw))
    }

    fn start(feed: &mut Questions) {
        assert_eq!(
            feed.progress(2),
            Some(json!({"id":2,"method":SUBSCRIBE_SINGLE}))
        );
        reply(feed, json!({"questions":[summary()]})).unwrap();
        assert_eq!(
            feed.progress(3),
            Some(json!({"id":3,"method":"question_read","params":{"id":Q}}))
        );
    }

    #[test]
    fn changes_during_a_read_refresh_the_list_before_presenting() {
        let mut feed = Questions::new();
        start(&mut feed);
        feed.changed();
        feed.changed();
        assert!(feed.progress(4).is_none());
        reply(&mut feed, json!({"question":summary(),"form":form()})).unwrap();
        assert!(feed.active().is_none());
        assert_eq!(
            feed.progress(4),
            Some(json!({"id":4,"method":"question_list"}))
        );
        reply(&mut feed, json!({"questions":[]})).unwrap();
        assert!(feed.active().is_none());
        assert!(!feed.can_progress());
    }

    #[test]
    fn current_id_and_origin_are_required_and_response_is_sent_once() {
        let mut invalid = Questions::new();
        start(&mut invalid);
        let mut changed = summary();
        changed["origin"]["run_id"] = json!(OTHER);
        assert_eq!(
            reply(&mut invalid, json!({"question":changed,"form":form()})),
            Err(Error::Protocol)
        );

        let mut feed = Questions::new();
        start(&mut feed);
        reply(&mut feed, json!({"question":summary(),"form":form()})).unwrap();
        let question = feed.active().unwrap();
        assert_eq!(question.origin().pane_label.as_deref(), Some("Pane"));
        assert!(
            feed.respond(4, Uuid::parse_str(OTHER).unwrap(), Some(0))
                .unwrap()
                .is_none()
        );
        feed.changed();
        assert!(feed.respond(5, question.id(), Some(0)).unwrap().is_none());
        assert_eq!(feed.progress(6).unwrap()["method"], "question_list");
        reply(&mut feed, json!({"questions":[summary()]})).unwrap();
        assert_eq!(
            feed.respond(7, question.id(), Some(0)).unwrap(),
            Some(json!({
                "id":7,"method":"question_respond",
                "params":{"id":Q,"run_id":RUN,"action":"answer","answers":{"choice":"one"}}
            }))
        );
        assert!(feed.responding());
        assert!(feed.respond(8, question.id(), None).unwrap().is_none());
        reply(&mut feed, json!({"accepted":true})).unwrap();
        assert!(feed.active().is_none());
        assert_eq!(feed.progress(9).unwrap()["method"], "question_list");
    }

    #[test]
    fn replies_with_presentation_and_repeated_list_ids_are_rejected() {
        let mut feed = Questions::new();
        feed.progress(2).unwrap();
        assert_eq!(
            reply(&mut feed, json!({"questions":[summary(), summary()]})),
            Err(Error::Protocol)
        );

        let mut feed = Questions::new();
        start(&mut feed);
        assert_eq!(
            reply(
                &mut feed,
                json!({"question":summary(),"form":form(),"presentation":{}})
            ),
            Err(Error::Protocol)
        );
    }
}
