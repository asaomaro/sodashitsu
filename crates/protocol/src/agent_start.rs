//! Bounded request and two-stage receipt for starting an engine in a shell.
use crate::{agent_keys::Outcome, agent_report::Engine, pane_invocation::parse_id};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

pub const METHOD: &str = "agent_start";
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
    pub engine: Engine,
    pub argv: Vec<String>,
}
impl Request {
    pub fn parse(value: &Value) -> Option<Self> {
        let fields = value.as_object().filter(|v| v.len() == 5)?;
        let target = Target::read(fields)?;
        let engine = Engine::parse(fields.get("engine")?.as_str()?)?;
        let argv: Vec<String> = fields
            .get("argv")?
            .as_array()?
            .iter()
            .map(|v| v.as_str().map(str::to_owned))
            .collect::<Option<_>>()?;
        valid_argv(&argv).then_some(Self {
            target,
            engine,
            argv,
        })
    }
    pub fn parameters(target: Target, engine: Engine, argv: &[String]) -> Option<Value> {
        valid_argv(argv).then(|| json!({"workspace_id":target.workspace_id,"pane_id":target.pane_id,"run_id":target.run_id,"engine":engine.as_str(),"argv":argv}))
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
    pub engine: &'static str,
    pub interrupt: Stage,
    pub command: Stage,
}
impl Reply {
    pub fn parse(value: &Value, target: Target, engine: Engine) -> Option<Self> {
        let fields = value.as_object().filter(|v| v.len() == 4)?;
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
            engine: engine.as_str(),
            interrupt,
            command,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn request_and_receipt_bounds_and_correlation() {
        let target =
            Target::new(Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3)).unwrap();
        let argv = vec!["".into(), "a' $x".into()];
        assert!(
            Request::parse(&Request::parameters(target, Engine::Claude, &argv).unwrap()).is_some()
        );
        assert!(!valid_argv(&["\n".into()]));
        assert!(!valid_argv(&vec![String::new(); 65]));
        assert!(!valid_argv(&["x".repeat(4001)]));
        let mut receipt = json!({"target":target,"engine":"claude","interrupt":{"expected_bytes":1,"write":{"outcome":"written","bytes":1}},"command":{"expected_bytes":null,"write":{"outcome":"unwritten"}}});
        assert!(Reply::parse(&receipt, target, Engine::Claude).is_some());
        receipt["target"]["run_id"] = json!(Uuid::from_u128(4));
        assert!(Reply::parse(&receipt, target, Engine::Claude).is_none());
    }
}
