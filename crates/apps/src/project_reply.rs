//! Bounded observations only; parsing these values grants no authority.
use crate::{Error, Id, Result, SourceRevision, limits};
use serde_json::Value;
use sodashitsu_protocol::json::{self, Limits};

fn parse(bytes: &[u8], size: usize, depth: usize, nodes: usize) -> Result<Value> {
    json::parse(
        bytes,
        Limits {
            input_bytes: size,
            output_bytes: size,
            max_depth: depth,
            max_nodes: nodes,
        },
    )
    .map_err(crate::json_error)
}
fn exact<'a>(value: &'a Value, keys: &[&str]) -> Result<&'a serde_json::Map<String, Value>> {
    let map = value.as_object().ok_or(Error::Invalid)?;
    if map.len() != keys.len() || keys.iter().any(|k| !map.contains_key(*k)) {
        return Err(Error::Invalid);
    }
    Ok(map)
}
fn id(value: &Value) -> Result<Id> {
    Id::parse(value.as_str().ok_or(Error::Invalid)?)
}

/// A catalog's identifying fields, after checking its bounded envelope.
#[derive(Clone, Debug)]
pub struct ProjectCatalog {
    epoch: Id,
    workspace_id: Id,
    source_revision: SourceRevision,
}
impl ProjectCatalog {
    pub fn parse(bytes: &[u8], expected: Id) -> Result<Self> {
        let v = parse(bytes, limits::CATALOG_BYTES, 32, 65536)?;
        let m = exact(
            &v,
            &[
                "epoch",
                "workspace_id",
                "source_revision",
                "candidates",
                "instances",
            ],
        )?;
        let workspace_id = id(&m["workspace_id"])?;
        if workspace_id != expected
            || !m["candidates"]
                .as_array()
                .is_some_and(|v| v.iter().all(Value::is_object))
            || !m["instances"]
                .as_array()
                .is_some_and(|v| v.iter().all(Value::is_object))
        {
            return Err(Error::Invalid);
        }
        Ok(Self {
            epoch: id(&m["epoch"])?,
            workspace_id,
            source_revision: SourceRevision::new(
                m["source_revision"].as_u64().ok_or(Error::Invalid)?,
            )?,
        })
    }
    pub fn epoch(&self) -> Id {
        self.epoch
    }
    pub fn workspace_id(&self) -> Id {
        self.workspace_id
    }
    pub fn source_revision(&self) -> SourceRevision {
        self.source_revision
    }
}

/// A config journal observation, retaining the decoded bounded inner result.
#[derive(Clone, Debug)]
pub struct ConfigOperation {
    value: Value,
    result: Option<Value>,
}

/// Typed SetProject completion. It is an observation, not authorization or a
/// claim that a later state still matches the operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectCompletion {
    pub updated: bool,
    pub source_revision: SourceRevision,
}
impl ConfigOperation {
    pub fn parse(bytes: &[u8], expected: Id) -> Result<Self> {
        // The outer journal and its encoded inner JSON have separate budgets.
        let value = parse(bytes, 512 * 1024 + 4096, 4, 32)?;
        let m = exact(
            &value,
            &[
                "operation_id",
                "domain",
                "status",
                "effect",
                "delivery",
                "cleanup_incomplete",
                "error",
                "result_json",
                "author_error",
            ],
        )?;
        if id(&m["operation_id"])? != expected
            || m["domain"] != "config"
            || !matches!(
                m["status"].as_str(),
                Some("queued" | "running" | "succeeded" | "rejected" | "uncertain")
            )
            || !matches!(
                m["effect"].as_str(),
                Some("none" | "enqueued" | "applied" | "unknown")
            )
            || !matches!(
                m["delivery"].as_str(),
                Some("queued" | "not_sent" | "enqueued" | "unknown")
            )
            || !m["cleanup_incomplete"].is_boolean()
            || !(m["error"].is_null()
                || matches!(
                    m["error"].as_str(),
                    Some(
                        "unauthorized"
                            | "conflict"
                            | "not_found"
                            | "busy"
                            | "closed"
                            | "invalid_input"
                            | "cleanup_incomplete"
                            | "persistence_failed"
                            | "unavailable"
                            | "deadline"
                    )
                ))
            || !m["author_error"].is_null()
        {
            return Err(Error::Invalid);
        }
        let status = m["status"].as_str().unwrap();
        let effect = m["effect"].as_str().unwrap();
        let delivery = if effect == "enqueued" {
            "enqueued"
        } else if status == "queued" {
            "queued"
        } else if effect == "none" {
            "not_sent"
        } else {
            "unknown"
        };
        if m["delivery"] != delivery
            || (status == "queued"
                && (effect != "none"
                    || !m["error"].is_null()
                    || !m["result_json"].is_null()
                    || m["cleanup_incomplete"] != false))
            || (status == "running"
                && (effect != "unknown"
                    || !m["error"].is_null()
                    || !m["result_json"].is_null()
                    || m["cleanup_incomplete"] != false))
            || (status == "succeeded"
                && (effect != "applied" || !m["error"].is_null() || m["result_json"].is_null()))
            || (status == "rejected" && (effect != "none" || m["error"].is_null()))
            || (status == "uncertain" && effect == "none")
        {
            return Err(Error::Invalid);
        }
        let result = match &m["result_json"] {
            Value::Null => None,
            Value::String(s) => {
                let inner = parse(
                    s.as_bytes(),
                    limits::RESULT_BYTES,
                    limits::RESULT_DEPTH,
                    limits::RESULT_NODES,
                )?;
                let r = exact(&inner, &["outcome", "published", "source_revision"])?;
                if !r["published"].is_boolean()
                    || !(r["outcome"].is_null() || r["outcome"].is_object())
                {
                    return Err(Error::Invalid);
                }
                if !r["source_revision"].is_null() {
                    SourceRevision::new(r["source_revision"].as_u64().ok_or(Error::Invalid)?)?;
                }
                Some(inner)
            }
            _ => return Err(Error::Invalid),
        };
        Ok(Self { value, result })
    }
    pub fn value(&self) -> &Value {
        &self.value
    }
    pub fn result(&self) -> Option<&Value> {
        self.result.as_ref()
    }
    pub fn source_revision(&self) -> Option<SourceRevision> {
        self.result
            .as_ref()?
            .get("source_revision")?
            .as_u64()
            .and_then(|v| SourceRevision::new(v).ok())
    }
    /// Projection for SetProject only. Other valid config outcomes remain
    /// available through `result` without being interpreted as project edits.
    pub fn project_updated(&self) -> Option<bool> {
        let outcome = self.result.as_ref()?.get("outcome")?.as_object()?;
        (outcome.len() == 1)
            .then(|| outcome.get("updated")?.as_bool())
            .flatten()
    }
    pub fn project_completion(&self) -> Option<ProjectCompletion> {
        let result = self.result.as_ref()?;
        if self.value["status"] != "succeeded"
            || self.value["effect"] != "applied"
            || self.value["cleanup_incomplete"] != false
            || result["published"] != true
        {
            return None;
        }
        Some(ProjectCompletion {
            updated: self.project_updated()?,
            source_revision: self.source_revision()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const A: &str = "11111111-1111-4111-8111-111111111111";
    const B: &str = "22222222-2222-4222-8222-222222222222";
    fn bytes(v: Value) -> Vec<u8> {
        serde_json::to_vec(&v).unwrap()
    }
    #[test]
    fn catalog_binds_workspace_and_exposes_revision() {
        let v =
            json!({"epoch":A,"workspace_id":B,"source_revision":17,"candidates":[],"instances":[]});
        let parsed = ProjectCatalog::parse(&bytes(v.clone()), Id::parse(B).unwrap()).unwrap();
        assert_eq!(parsed.source_revision().get(), 17);
        assert!(ProjectCatalog::parse(&bytes(v.clone()), Id::parse(A).unwrap()).is_err());
        let mut invalid = v;
        invalid["source_revision"] = json!(0);
        assert!(ProjectCatalog::parse(&bytes(invalid), Id::parse(B).unwrap()).is_err());
    }
    #[test]
    fn operation_binds_id_and_parses_inner_without_losing_other_outcomes() {
        let inner = json!({"outcome":{"pane_id":B},"published":true,"source_revision":7});
        let mut v = json!({"operation_id":A,"domain":"config","status":"succeeded","effect":"applied","delivery":"unknown","cleanup_incomplete":false,"error":null,"result_json":inner.to_string(),"author_error":null});
        let op = ConfigOperation::parse(&bytes(v.clone()), Id::parse(A).unwrap()).unwrap();
        assert_eq!(op.result(), Some(&inner));
        assert_eq!(op.source_revision().unwrap().get(), 7);
        assert_eq!(op.project_updated(), None);
        assert!(ConfigOperation::parse(&bytes(v.clone()), Id::parse(B).unwrap()).is_err());
        let mut wrong_domain = v.clone();
        wrong_domain["domain"] = json!("call");
        assert!(ConfigOperation::parse(&bytes(wrong_domain), Id::parse(A).unwrap()).is_err());
        v["result_json"] = json!("{\"outcome\":null,\"outcome\":null}");
        assert!(ConfigOperation::parse(&bytes(v), Id::parse(A).unwrap()).is_err());
    }
    #[test]
    fn config_rejection_accepts_only_known_error_codes() {
        let mut v = json!({"operation_id":A,"domain":"config","status":"rejected","effect":"none","delivery":"not_sent","cleanup_incomplete":false,"error":"conflict","result_json":null,"author_error":null});
        for code in [
            "unauthorized",
            "conflict",
            "not_found",
            "busy",
            "closed",
            "invalid_input",
            "cleanup_incomplete",
            "persistence_failed",
            "unavailable",
            "deadline",
        ] {
            v["error"] = json!(code);
            assert!(
                ConfigOperation::parse(&bytes(v.clone()), Id::parse(A).unwrap()).is_ok(),
                "{code}"
            );
        }
        v["error"] = json!("future_unknown");
        assert!(ConfigOperation::parse(&bytes(v), Id::parse(A).unwrap()).is_err());
    }
    #[test]
    fn project_completion_requires_a_clean_published_success_and_accepts_noop() {
        let inner = json!({"outcome":{"updated":false},"published":true,"source_revision":7});
        let mut v = json!({"operation_id":A,"domain":"config","status":"succeeded","effect":"applied","delivery":"unknown","cleanup_incomplete":false,"error":null,"result_json":inner.to_string(),"author_error":null});
        let op = ConfigOperation::parse(&bytes(v.clone()), Id::parse(A).unwrap()).unwrap();
        assert_eq!(
            op.project_completion(),
            Some(ProjectCompletion {
                updated: false,
                source_revision: SourceRevision::new(7).unwrap()
            })
        );
        v["cleanup_incomplete"] = json!(true);
        assert!(
            ConfigOperation::parse(&bytes(v.clone()), Id::parse(A).unwrap())
                .unwrap()
                .project_completion()
                .is_none()
        );
        v["delivery"] = json!("not_sent");
        assert!(ConfigOperation::parse(&bytes(v), Id::parse(A).unwrap()).is_err());
    }
}
