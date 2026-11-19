//! Requests for an additional instruction on an existing operator-side task.
use super::PARAMS_BYTES;
use crate::{Error, Id, RelativePath, Result, Target, codec};
use serde_json::{Value, json};

pub const PROMPT_METHOD: &str = "task.operator_prompt";
pub const PROMPT_STATUS_METHOD: &str = "task.operator_prompt_status";
pub const MAX_PROMPT_RECEIPTS: usize = 16;

fn checked_path(value: &Value) -> Result<RelativePath> {
    let path = codec::path(value)?;
    check_path(&path)?;
    Ok(path)
}

fn check_path(path: &RelativePath) -> Result<()> {
    if path.as_str().chars().any(char::is_control) {
        return Err(Error::Invalid);
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    target: Target,
    request_id: Id,
    task_file: RelativePath,
}

impl Prompt {
    const FIELDS: &[&str] = &["pane_id", "instance_id", "request_id", "task_file"];

    pub fn new(target: Target, request_id: Id, task_file: RelativePath) -> Result<Self> {
        check_path(&task_file)?;
        let prompt = Self {
            target,
            request_id,
            task_file,
        };
        codec::bounded_keys(&prompt.to_value(), Self::FIELDS, PARAMS_BYTES)?;
        Ok(prompt)
    }

    pub fn from_value(value: Value) -> Result<Self> {
        codec::bounded_keys(&value, Self::FIELDS, PARAMS_BYTES)?;
        Ok(Self {
            target: parse_target(&value)?,
            request_id: codec::id(&value["request_id"])?,
            task_file: checked_path(&value["task_file"])?,
        })
    }

    pub fn target(&self) -> &Target {
        &self.target
    }

    pub fn request_id(&self) -> Id {
        self.request_id
    }

    pub fn task_file(&self) -> &RelativePath {
        &self.task_file
    }

    pub fn to_value(&self) -> Value {
        json!({
            "pane_id": self.target.pane_id(),
            "instance_id": self.target.instance_id(),
            "request_id": self.request_id,
            "task_file": self.task_file
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptRef {
    pub target: Target,
    pub request_id: Id,
    pub instruction_id: Id,
}

impl PromptRef {
    pub fn from_value(value: Value) -> Result<Self> {
        codec::bounded_keys(
            &value,
            &["pane_id", "instance_id", "request_id", "instruction_id"],
            PARAMS_BYTES,
        )?;
        Ok(Self {
            target: parse_target(&value)?,
            request_id: codec::id(&value["request_id"])?,
            instruction_id: codec::id(&value["instruction_id"])?,
        })
    }

    pub fn to_value(&self) -> Value {
        json!({
            "pane_id": self.target.pane_id(),
            "instance_id": self.target.instance_id(),
            "request_id": self.request_id,
            "instruction_id": self.instruction_id
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptReceipt {
    pub request_id: Id,
    pub instruction_id: Id,
    pub task_file: RelativePath,
    pub state: PromptState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptState {
    Queued,
    Delivering,
    Completed(PromptOutcome),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptOutcome {
    Sent,
    Failed,
    Unknown,
}

impl PromptOutcome {
    pub(crate) fn parse(name: &str) -> Result<Self> {
        match name {
            "sent" => Ok(Self::Sent),
            "failed" => Ok(Self::Failed),
            "unknown" => Ok(Self::Unknown),
            _ => Err(Error::Invalid),
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::Failed => "failed",
            Self::Unknown => "unknown",
        }
    }
}

impl PromptReceipt {
    pub fn from_value(value: Value) -> Result<Self> {
        codec::reply_keys(
            &value,
            &["request_id", "instruction_id", "task_file", "state"],
        )?;
        let state = match codec::text(&value["state"])? {
            "queued" => PromptState::Queued,
            "delivering" => PromptState::Delivering,
            name => PromptState::Completed(PromptOutcome::parse(name)?),
        };
        Ok(Self {
            request_id: codec::id(&value["request_id"])?,
            instruction_id: codec::id(&value["instruction_id"])?,
            task_file: checked_path(&value["task_file"])?,
            state,
        })
    }

    pub fn to_value(&self) -> Value {
        json!({
            "request_id": self.request_id,
            "instruction_id": self.instruction_id,
            "task_file": self.task_file,
            "state": match self.state {
                PromptState::Queued => "queued",
                PromptState::Delivering => "delivering",
                PromptState::Completed(outcome) => outcome.name(),
            }
        })
    }
}

fn parse_target(value: &Value) -> Result<Target> {
    Ok(Target::new(
        codec::id(&value["pane_id"])?,
        codec::id(&value["instance_id"])?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: &str = "9909396f-0463-4099-82af-95ac6815ec65";
    const SECOND: &str = "9909396f-0463-4099-82af-95ac6815ec66";

    #[test]
    fn prompt_checks_the_exact_inputs_and_relative_path_budget() {
        let input = json!({"pane_id": FIRST, "instance_id": SECOND, "request_id": FIRST,
                           "task_file": "tasks/続き.md"});
        assert_eq!(Prompt::from_value(input.clone()).unwrap().to_value(), input);
        for path in ["/absolute.md", "../escape.md", "new\nline.md", ""] {
            let mut invalid = input.clone();
            invalid["task_file"] = json!(path);
            assert!(Prompt::from_value(invalid).is_err());
        }
        let mut over_budget = input.clone();
        over_budget["task_file"] = json!("\"".repeat(3000));
        assert!(Prompt::from_value(over_budget).is_err());
        let mut extra = input;
        extra["body"] = json!("unexpected");
        assert!(Prompt::from_value(extra).is_err());
    }

    #[test]
    fn prompt_status_and_receipt_are_scoped_and_have_no_body() {
        let reference = json!({"pane_id": FIRST, "instance_id": SECOND, "request_id": FIRST,
                               "instruction_id": SECOND});
        assert_eq!(
            PromptRef::from_value(reference.clone()).unwrap().to_value(),
            reference
        );
        let receipt = json!({"request_id": FIRST, "instruction_id": SECOND,
                             "task_file": "more.md", "state": "queued"});
        assert_eq!(
            PromptReceipt::from_value(receipt.clone())
                .unwrap()
                .to_value(),
            receipt
        );
        let mut delivering = receipt.clone();
        delivering["state"] = json!("delivering");
        assert_eq!(
            PromptReceipt::from_value(delivering.clone())
                .unwrap()
                .to_value(),
            delivering
        );
        for outcome in ["sent", "failed", "unknown"] {
            let mut completed = receipt.clone();
            completed["state"] = json!(outcome);
            assert_eq!(
                PromptReceipt::from_value(completed.clone())
                    .unwrap()
                    .to_value(),
                completed
            );
        }
        let mut invalid = receipt.clone();
        invalid["state"] = json!("worked");
        assert!(PromptReceipt::from_value(invalid).is_err());
        for key in ["body", "claim", "location"] {
            let mut extra = receipt.clone();
            extra[key] = json!("private");
            assert!(PromptReceipt::from_value(extra).is_err());
        }
    }
}
