//! Bounded request and two-stage receipt for starting an engine in a shell.
use crate::{
    agent_keys::Outcome, agent_kind::AgentKind, agent_names::AgentName, pane_invocation::parse_id,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

pub const METHOD: &str = "agent_start";
pub const NAME_STATUS_METHOD: &str = "agent_start_name_status";
pub const NAME_STATUS_BYTES: usize = 1024;
pub const REQUEST_BYTES: usize = 12 * 1024;
pub const REPLY_BYTES: usize = 1024;
pub const MAX_ARGS: usize = 64;
pub const MAX_ARG_BYTES: usize = 4000;
pub const MAX_LINE_BYTES: usize = 4000;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct Target {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
}
impl Target {
    pub fn new(workspace_id: Uuid, pane_id: Uuid, run_id: Uuid) -> Option<Self> {
        let ids = [workspace_id, pane_id, run_id];
        if ids
            .iter()
            .enumerate()
            .any(|(i, id)| id.is_nil() || ids[..i].contains(id))
        {
            return None;
        }
        Some(Self {
            workspace_id,
            pane_id,
            run_id,
        })
    }
    fn read(fields: &Map<String, Value>) -> Option<Self> {
        let id = |name| fields.get(name).and_then(Value::as_str).and_then(parse_id);
        Self::new(id("workspace_id")?, id("pane_id")?, id("run_id")?)
    }
}

pub fn valid_argv(argv: &[String]) -> bool {
    argv.len() <= MAX_ARGS
        && argv.iter().all(|arg| arg.chars().all(|c| !c.is_control()))
        && argv
            .iter()
            .try_fold(0usize, |n, arg| n.checked_add(arg.len()))
            .is_some_and(|n| n <= MAX_ARG_BYTES)
}

#[derive(Debug)]
pub struct Request {
    pub target: Target,
    pub engine: AgentKind,
    pub argv: Vec<String>,
    pub initial_name: Option<InitialName>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InitialName {
    pub name: AgentName,
    pub name_wait_ms: u32,
}
impl Request {
    pub fn parse(value: &Value) -> Option<Self> {
        let fields = value.as_object().filter(|v| v.len() == 5 || v.len() == 7)?;
        let target = Target::read(fields)?;
        let engine = AgentKind::parse(fields.get("engine")?.as_str()?)?;
        let argv: Vec<String> = fields
            .get("argv")?
            .as_array()?
            .iter()
            .map(|v| v.as_str().map(str::to_owned))
            .collect::<Option<_>>()?;
        let initial_name = match (fields.get("name"), fields.get("name_wait_ms")) {
            (None, None) if fields.len() == 5 => None,
            (Some(name), Some(wait)) if fields.len() == 7 => {
                let name = serde_json::from_value(name.clone()).ok()?;
                let name_wait_ms = u32::try_from(wait.as_u64()?)
                    .ok()
                    .filter(|ms| (1..=300_000).contains(ms))?;
                Some(InitialName { name, name_wait_ms })
            }
            _ => return None,
        };
        valid_argv(&argv).then_some(Self {
            target,
            engine,
            argv,
            initial_name,
        })
    }
    pub fn parameters(target: Target, engine: AgentKind, argv: &[String]) -> Option<Value> {
        valid_argv(argv).then(|| json!({"workspace_id":target.workspace_id,"pane_id":target.pane_id,"run_id":target.run_id,"engine":engine.as_str(),"argv":argv}))
    }
    pub fn parameters_named(
        target: Target,
        engine: AgentKind,
        argv: &[String],
        name: AgentName,
        name_wait_ms: u32,
    ) -> Option<Value> {
        (valid_argv(argv) && (1..=300_000).contains(&name_wait_ms)).then(|| json!({"workspace_id":target.workspace_id,"pane_id":target.pane_id,"run_id":target.run_id,"engine":engine.as_str(),"argv":argv,"name":name,"name_wait_ms":name_wait_ms}))
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Stage {
    pub expected_bytes: Option<usize>,
    pub write: Outcome,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Reply {
    pub target: Target,
    pub engine: AgentKind,
    pub interrupt: Stage,
    pub command: Stage,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation_id: Option<Uuid>,
}
impl Reply {
    pub fn parse(value: &Value, target: Target, engine: AgentKind) -> Option<Self> {
        Self::parse_inner(value, target, engine, false)
    }
    pub fn parse_named(value: &Value, target: Target, engine: AgentKind) -> Option<Self> {
        Self::parse_inner(value, target, engine, true)
    }
    fn parse_inner(value: &Value, target: Target, engine: AgentKind, named: bool) -> Option<Self> {
        let fields = value
            .as_object()
            .filter(|v| v.len() == if named { 5 } else { 4 })?;
        let operation_id = if named {
            let id = fields.get("operation_id")?.as_str().and_then(parse_id)?;
            if [target.workspace_id, target.pane_id, target.run_id].contains(&id) {
                return None;
            }
            Some(id)
        } else {
            None
        };
        let tf = fields.get("target")?.as_object().filter(|v| v.len() == 3)?;
        if Target::read(tf)? != target || fields.get("engine")?.as_str()? != engine.as_str() {
            return None;
        }
        fn stage(value: &Value, interrupt: bool) -> Option<Stage> {
            let fields = value.as_object().filter(|v| v.len() == 2)?;
            let expected_bytes = match fields.get("expected_bytes")? {
                Value::Null => None,
                v => Some(usize::try_from(v.as_u64()?).ok()?),
            };
            if expected_bytes.is_some_and(|n| {
                if interrupt {
                    n != 1
                } else {
                    !(3..=MAX_LINE_BYTES + 15).contains(&n)
                }
            }) {
                return None;
            }
            let write = Outcome::deserialize(fields.get("write")?).ok()?;
            match write {
                Outcome::Written { bytes } if Some(bytes) != expected_bytes => return None,
                Outcome::Partial { bytes }
                    if expected_bytes.is_none_or(|n| bytes == 0 || bytes >= n) =>
                {
                    return None;
                }
                _ => (),
            }
            Some(Stage {
                expected_bytes,
                write,
            })
        }
        let interrupt = stage(fields.get("interrupt")?, true)?;
        let command = stage(fields.get("command")?, false)?;
        if !matches!(interrupt.write, Outcome::Written { bytes: 1 })
            && !matches!(command.write, Outcome::Unwritten)
        {
            return None;
        }
        Some(Self {
            target,
            engine,
            interrupt,
            command,
            operation_id,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NameStatusRequest {
    pub operation_id: Uuid,
}
impl NameStatusRequest {
    pub fn parameters(self) -> Value {
        json!({"operation_id": self.operation_id})
    }
    pub fn parse(value: &Value) -> Option<Self> {
        let fields = value.as_object().filter(|f| f.len() == 1)?;
        Some(Self {
            operation_id: fields.get("operation_id")?.as_str().and_then(parse_id)?,
        })
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameFailure {
    WrongEngine,
    RunChanged,
    Cancelled,
    Expired,
}
impl NameFailure {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WrongEngine => "wrong_engine",
            Self::RunChanged => "run_changed",
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum NameStatus {
    Pending,
    Bound { agent_id: Uuid },
    Failed { error: NameFailure },
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct NameStatusReply {
    pub target: Target,
    pub operation_id: Uuid,
    #[serde(flatten)]
    pub status: NameStatus,
}
impl NameStatusReply {
    pub fn parse(value: &Value, target: Target, operation_id: Uuid) -> Option<Self> {
        let fields = value.as_object()?;
        if Target::read(fields.get("target")?.as_object().filter(|f| f.len() == 3)?)? != target
            || fields.get("operation_id")?.as_str().and_then(parse_id)? != operation_id
            || [target.workspace_id, target.pane_id, target.run_id].contains(&operation_id)
        {
            return None;
        }
        let status = match fields.get("status")?.as_str()? {
            "pending" if fields.len() == 3 => NameStatus::Pending,
            "bound" if fields.len() == 4 => {
                let agent_id = fields.get("agent_id")?.as_str().and_then(parse_id)?;
                if [
                    target.workspace_id,
                    target.pane_id,
                    target.run_id,
                    operation_id,
                ]
                .contains(&agent_id)
                {
                    return None;
                }
                NameStatus::Bound { agent_id }
            }
            "failed" if fields.len() == 4 => NameStatus::Failed {
                error: serde_json::from_value(fields.get("error")?.clone()).ok()?,
            },
            _ => return None,
        };
        Some(Self {
            target,
            operation_id,
            status,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_start_status_and_receipts_are_strictly_correlated() {
        let target =
            Target::new(Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3)).unwrap();
        let operation_id = Uuid::from_u128(4);
        let request = NameStatusRequest { operation_id };
        assert_eq!(
            NameStatusRequest::parse(&request.parameters()),
            Some(request)
        );
        let mut value = json!({"target":target,"operation_id":operation_id,"status":"bound","agent_id":Uuid::from_u128(5)});
        assert_eq!(
            NameStatusReply::parse(&value, target, operation_id)
                .unwrap()
                .status,
            NameStatus::Bound {
                agent_id: Uuid::from_u128(5)
            }
        );
        value["extra"] = json!(true);
        assert!(NameStatusReply::parse(&value, target, operation_id).is_none());
        value.as_object_mut().unwrap().remove("extra");
        value["agent_id"] = json!(target.run_id);
        assert!(NameStatusReply::parse(&value, target, operation_id).is_none());
        value["status"] = json!("failed");
        value.as_object_mut().unwrap().remove("agent_id");
        value["error"] = json!("wrong_engine");
        assert_eq!(
            NameStatusReply::parse(&value, target, operation_id)
                .unwrap()
                .status,
            NameStatus::Failed {
                error: NameFailure::WrongEngine
            }
        );
        value["error"] = json!("invented");
        assert!(NameStatusReply::parse(&value, target, operation_id).is_none());
        let mut receipt = json!({"target":target,"engine":"claude","operation_id":operation_id,"interrupt":{"expected_bytes":1,"write":{"outcome":"written","bytes":1}},"command":{"expected_bytes":null,"write":{"outcome":"unwritten"}}});
        assert!(Reply::parse_named(&receipt, target, AgentKind::Claude).is_some());
        assert!(Reply::parse(&receipt, target, AgentKind::Claude).is_none());
        receipt["operation_id"] = json!(target.pane_id);
        assert!(Reply::parse_named(&receipt, target, AgentKind::Claude).is_none());
    }

    #[test]
    fn all_interactive_kinds_are_accepted_and_unknown_kinds_rejected() {
        let target =
            Target::new(Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3)).unwrap();
        for engine in AgentKind::ALL {
            let value = Request::parameters(target, engine, &[]).unwrap();
            assert_eq!(Request::parse(&value).unwrap().engine, engine);
        }
        let mut value = Request::parameters(target, AgentKind::Claude, &[]).unwrap();
        for bad in [json!("unknown"), json!("shell"), json!({"kind":"claude"})] {
            value["engine"] = bad;
            assert!(Request::parse(&value).is_none());
        }
    }
    #[test]
    fn request_and_receipt_bounds_and_correlation() {
        let target =
            Target::new(Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3)).unwrap();
        let argv = vec!["".into(), "a' $x".into()];
        assert!(
            Request::parse(&Request::parameters(target, AgentKind::Claude, &argv).unwrap())
                .is_some()
        );
        assert!(!valid_argv(&["\n".into()]));
        assert!(!valid_argv(&vec![String::new(); 65]));
        assert!(!valid_argv(&["x".repeat(4001)]));
        let name = AgentName::parse("worker").unwrap();
        let named =
            Request::parameters_named(target, AgentKind::Claude, &argv, name, 300_000).unwrap();
        assert!(Request::parse(&named).is_some());
        let mut wrong = Request::parameters(target, AgentKind::Claude, &argv).unwrap();
        wrong["unknown1"] = json!(true);
        wrong["unknown2"] = json!(true);
        assert!(Request::parse(&wrong).is_none());
        let mut wrong = named.clone();
        wrong.as_object_mut().unwrap().remove("name_wait_ms");
        assert!(Request::parse(&wrong).is_none());
        for value in [json!(null), json!(0), json!(300001)] {
            let mut wrong = named.clone();
            wrong["name_wait_ms"] = value;
            assert!(Request::parse(&wrong).is_none());
        }
        let mut wrong = named;
        wrong["name"] = json!(null);
        assert!(Request::parse(&wrong).is_none());
        let mut receipt = json!({"target":target,"engine":"claude","interrupt":{"expected_bytes":1,"write":{"outcome":"written","bytes":1}},"command":{"expected_bytes":null,"write":{"outcome":"unwritten"}}});
        assert!(Reply::parse(&receipt, target, AgentKind::Claude).is_some());
        receipt["target"]["run_id"] = json!(Uuid::from_u128(4));
        assert!(Reply::parse(&receipt, target, AgentKind::Claude).is_none());
    }
}
