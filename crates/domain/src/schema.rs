use crate::{Error, Result, scalars::*};
use serde_json::{Map, Value};
use std::collections::HashSet;
type Check = fn(Value) -> Result<Value>;
struct Field(&'static str, Check, Missing);
enum Missing {
    Required,
    Optional,
    Default(fn() -> Value),
}
fn r(name: &'static str, check: Check) -> Field {
    Field(name, check, Missing::Required)
}
fn o(name: &'static str, check: Check) -> Field {
    Field(name, check, Missing::Optional)
}
fn d(name: &'static str, check: Check, default: fn() -> Value) -> Field {
    Field(name, check, Missing::Default(default))
}
fn object(v: Value, fields: &[Field], strict: bool) -> Result<Value> {
    let Value::Object(mut input) = v else {
        return Err(Error::InvalidSession);
    };
    let mut output = Map::new();
    for Field(name, check, missing) in fields {
        let value = match input.remove(*name) {
            Some(v) => check(v)?,
            None => match missing {
                Missing::Required => return Err(Error::InvalidSession),
                Missing::Optional => continue,
                Missing::Default(make) => make(),
            },
        };
        output.insert((*name).into(), value);
    }
    if strict && !input.is_empty() {
        return Err(Error::InvalidSession);
    }
    Ok(Value::Object(output))
}
fn array(v: Value, check: Check, max: usize) -> Result<Value> {
    let Value::Array(a) = v else {
        return Err(Error::InvalidSession);
    };
    if a.len() > max {
        return Err(Error::InvalidSession);
    }
    a.into_iter()
        .map(check)
        .collect::<Result<Vec<_>>>()
        .map(Value::Array)
}
fn nullable(v: Value, check: Check) -> Result<Value> {
    if v.is_null() { Ok(v) } else { check(v) }
}
fn nullable_text(v: Value) -> Result<Value> {
    nullable(v, text)
}
fn nonempty(v: Value) -> Result<Value> {
    string(v, |s| !s.is_empty())
}
fn empty_array() -> Value {
    Value::Array(vec![])
}
fn empty_text() -> Value {
    Value::from("")
}
fn strings(v: Value) -> Result<Value> {
    array(v, text, usize::MAX)
}
fn record(v: Value, check: Check) -> Result<Value> {
    let Value::Object(map) = v else {
        return Err(Error::InvalidSession);
    };
    let mut out = Map::new();
    for (k, v) in map {
        // Zod's record output follows JS object assignment: __proto__ is omitted.
        if k != "__proto__" {
            out.insert(k, check(v)?);
        }
    }
    Ok(Value::Object(out))
}
fn layout(v: Value) -> Result<Value> {
    match v.get("type").and_then(Value::as_str) {
        Some("pane") => object(
            v,
            &[r("type", |v| choices(v, &["pane"])), r("paneId", text)],
            false,
        ),
        Some("split") => object(
            v,
            &[
                r("type", |v| choices(v, &["split"])),
                r("id", text),
                r("dir", |v| choices(v, &["right", "down"])),
                r("ratio", number),
                r("a", layout),
                r("b", layout),
            ],
            false,
        ),
        _ => Err(Error::InvalidSession),
    }
}
fn reference(v: Value) -> Result<Value> {
    object(
        v,
        &[
            r("kind", text),
            r("sessionId", text),
            r("reportedAt", number),
        ],
        false,
    )
}
fn pane(v: Value) -> Result<Value> {
    object(
        v,
        &[
            o("virtual", |v| {
                if v == true {
                    Ok(v)
                } else {
                    Err(Error::InvalidSession)
                }
            }),
            r("id", text),
            r("label", nullable_text),
            r("cwd", text),
            r("shell", text),
            o("status", |v| choices(v, &["running", "failed"])),
            o("agentSession", reference),
            o("agentSessionHistory", |v| array(v, reference, 8)),
        ],
        false,
    )
}
fn plugin(v: Value) -> Result<Value> {
    object(
        v,
        &[
            r("extensionKey", extension_key),
            r("display", display),
            o("mobileDisplay", display),
            o("terminalDisplay", display),
        ],
        false,
    )
}
fn extension_key(v: Value) -> Result<Value> {
    string(v, |s| (1..=4096).contains(&codepoints(s)))
}
fn native(v: Value) -> Result<Value> {
    choices(v, &["web-preview", "desktop", "vscode"])
}
fn view(v: Value) -> Result<Value> {
    object(
        v,
        &[
            o("terminal", |v| {
                object(
                    v,
                    &[r("format", |v| choices(v, &["text", "markdown", "html"]))],
                    true,
                )
            }),
            o("terminalDisplay", display),
            o("informationTarget", |v| choices(v, &["tab", "pane"])),
            r("id", uuid),
            r("extensionKey", extension_key),
            r("viewId", command),
            r("display", display),
            r("paneId", nonempty),
            r("target", |v| choices(v, &["tab", "pane"])),
            r("placement", |v| {
                choices(
                    v,
                    &[
                        "right",
                        "left",
                        "top",
                        "bottom",
                        "float",
                        "band-top",
                        "band-bottom",
                    ],
                )
            }),
        ],
        false,
    )
}
fn leaves<'a>(v: &'a Value, ids: &mut Vec<&'a str>) {
    if v["type"] == "pane" {
        ids.push(v["paneId"].as_str().expect("layout pane"));
    } else {
        leaves(&v["a"], ids);
        leaves(&v["b"], ids);
    }
}
fn tab(v: Value) -> Result<Value> {
    let t = object(
        v,
        &[
            r("id", text),
            r("label", text),
            r("focusedPaneId", text),
            r("zoomedPaneId", nullable_text),
            r("layout", layout),
            o("nativeView", native),
            o("plugin", plugin),
            o("perspective", |v| choices(v, &["terminal", "app"])),
            o("displayPaneId", text),
            o("views", |v| array(v, view, 16)),
            r("panes", |v| array(v, pane, usize::MAX)),
        ],
        false,
    )?;
    let panes = t["panes"].as_array().expect("panes");
    let views = t
        .get("views")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let anchor = t
        .get("displayPaneId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let virtuals: Vec<_> = panes.iter().filter(|p| p["virtual"] == true).collect();
    if anchor.is_none() && views.is_empty() {
        return if virtuals.is_empty() {
            Ok(t)
        } else {
            Err(Error::InvalidSession)
        };
    }
    let mut ids = vec![];
    leaves(&t["layout"], &mut ids);
    let workers: HashSet<_> = panes
        .iter()
        .filter(|p| p["virtual"] != true)
        .map(|p| p["id"].as_str().expect("id"))
        .collect();
    let valid_anchor = match anchor {
        Some(id) => virtuals.len() == 1 && virtuals[0]["id"] == id,
        None => virtuals.is_empty(),
    };
    let pane_ids: HashSet<_> = panes
        .iter()
        .map(|p| p["id"].as_str().expect("id"))
        .collect();
    let leaf_ids: HashSet<_> = ids.iter().copied().collect();
    let view_ids: HashSet<_> = views
        .iter()
        .map(|v| v["id"].as_str().expect("id"))
        .collect();
    if !valid_anchor
        || pane_ids.len() != panes.len()
        || ids.len() != workers.len()
        || leaf_ids.len() != ids.len()
        || !ids.iter().all(|id| workers.contains(id))
        || !leaf_ids.contains(t["focusedPaneId"].as_str().expect("focus"))
        || !(t["zoomedPaneId"].is_null()
            || leaf_ids.contains(t["zoomedPaneId"].as_str().expect("zoom")))
        || view_ids.len() != views.len()
        || !views.iter().all(|v| {
            if v["target"] == "tab" {
                anchor.is_some_and(|id| v["paneId"] == id)
            } else {
                leaf_ids.contains(v["paneId"].as_str().expect("view pane"))
            }
        })
    {
        return Err(Error::InvalidSession);
    }
    Ok(t)
}
fn settings(v: Value) -> Result<Value> {
    object(
        v,
        &[
            d(
                "model",
                |v| {
                    string(v, |s| {
                        s.is_empty()
                            || (codepoints(s) <= 200
                                && s.as_bytes()[0].is_ascii_alphanumeric()
                                && s.bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b"._:/@+-".contains(&b)))
                    })
                },
                empty_text,
            ),
            d(
                "effort",
                |v| {
                    choices(
                        v,
                        &[
                            "", "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
                        ],
                    )
                },
                empty_text,
            ),
        ],
        true,
    )
}
fn binding(v: Value) -> Result<Value> {
    let v = object(
        v,
        &[
            r("deviceId", device),
            r("paneId", uuid),
            r("kind", agent),
            r("name", |v| {
                string(v, |s| {
                    s.strip_prefix("asst-").is_some_and(|s| {
                        (1..=25).contains(&s.len())
                            && s.bytes()
                                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                    })
                })
            }),
            r("launchRequested", boolean),
            o("stopWhenIdle", boolean),
            o("launchSettings", settings),
            o("lastInstanceId", uuid),
            o("sessionId", |v| {
                string(v, |s| {
                    (1..=128).contains(&s.len())
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                })
            }),
        ],
        true,
    )?;
    if v["name"] != assistant_name(v["deviceId"].as_str().expect("device")) {
        return Err(Error::InvalidSession);
    }
    Ok(v)
}
fn workspace(v: Value) -> Result<Value> {
    object(
        v,
        &[
            o("assistant", binding),
            r("id", text),
            r("label", text),
            o("autoLabel", boolean),
            o("groupId", nullable_text),
            o("repoKey", nullable_text),
            o("isLinkedWorktree", boolean),
            o("worktreeKey", text),
            o("representative", boolean),
            r("cwd", text),
            o("projectDir", extension_key),
            r("activeTabId", text),
            r("tabs", |v| array(v, tab, usize::MAX)),
        ],
        false,
    )
}
fn group(v: Value) -> Result<Value> {
    object(
        v,
        &[r("id", text), r("label", text), r("collapsed", boolean)],
        false,
    )
}
fn sidebar(v: Value) -> Result<Value> {
    object(
        v,
        &[
            r("top", strings),
            r("groups", |v| record(v, strings)),
            r("ungrouped", strings),
        ],
        false,
    )
}
pub(crate) fn session(mut v: Value) -> Result<Value> {
    // Only these two optional fields have the source schema's catch(undefined).
    if let Some(input) = v.as_object_mut() {
        for (key, check) in [
            ("layout", sidebar as Check),
            ("repoGroups", (|v| record(v, text)) as Check),
        ] {
            if let Some(raw) = input.remove(key)
                && let Ok(value) = check(raw)
            {
                input.insert(key.into(), value);
            }
        }
    }
    object(
        v,
        &[
            r("schema", |v| {
                if v.as_f64() == Some(1.0) {
                    Ok(v)
                } else {
                    Err(Error::InvalidSession)
                }
            }),
            r("savedAt", text),
            d("groups", |v| array(v, group, usize::MAX), empty_array),
            r("workspaces", |v| array(v, workspace, usize::MAX)),
            o("layout", sidebar),
            o("repoGroups", |v| record(v, text)),
            r("focus", |v| {
                nullable(v, |v| {
                    object(
                        v,
                        &[r("workspaceId", text), r("tabId", text), r("paneId", text)],
                        false,
                    )
                })
            }),
        ],
        false,
    )
}
