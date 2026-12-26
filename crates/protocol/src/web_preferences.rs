//! Validated browser preferences shared by connected clients.
use crate::json::{self, Limits};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub const MAX_BYTES: usize = 256 * 1024;
pub fn limits() -> Limits {
    Limits {
        input_bytes: MAX_BYTES,
        output_bytes: MAX_BYTES,
        max_depth: 12,
        max_nodes: 4096,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Field {
    Theme,
    ThemeLight,
    ThemeDark,
    ThemeAuto,
    ButtonTheme,
    UiStyle,
    ThemeOverrides,
    StatusSymbols,
    KeyboardLockInFullscreen,
    ViewTitleVisible,
    PaneAgentNameVisible,
    PaneOuterBorders,
    PaneGaps,
    TabBarAlways,
    PaneFrameThickness,
    PaneBorders,
    TabBarPosition,
    TabBarRight,
    TabBarRightSeparator,
    Keys,
    SidebarRows,
    WorkspaceSort,
    AgentSort,
    UngroupedCollapsed,
    CollapsedAutoGroups,
    Scrollback,
    NewCwdPolicy,
    NewCwdPath,
    DisplayPanelInitial,
    DisplayPanelDock,
    DisplayBandEdge,
    Notify,
    NotifyHintPending,
    NotifyHintDone,
    Onboarding,
    ViewerTabs,
    ShellCwdTracking,
    AgentActionSettings,
    AgentHeaderActions,
    StatuslineSettings,
    SystemFooterSettings,
    WorkViewButtonVisible,
    ConnectionViewButtonVisible,
    Tui,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Values(BTreeMap<Field, Value>);
impl<'de> Deserialize<'de> for Values {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Self(BTreeMap::<Field, Value>::deserialize(deserializer)?);
        if value.valid() {
            Ok(value)
        } else {
            Err(serde::de::Error::custom("invalid web preferences values"))
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub revision: Option<Uuid>,
    pub values: Values,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    pub expected_revision: Option<Uuid>,
    pub set: Values,
    pub reset: Vec<Field>,
}
impl Values {
    pub fn valid(&self) -> bool {
        self.0.iter().all(|(f, v)| valid_field(*f, v))
            && serde_json::to_value(self)
                .ok()
                .is_some_and(|v| json::encode(&v, limits()).is_ok())
    }
}
impl Patch {
    pub fn parse(value: Value) -> Result<Self, String> {
        json::encode(&value, limits()).map_err(|e| e.to_string())?;
        if !value
            .as_object()
            .is_some_and(|m| m.contains_key("expected_revision"))
        {
            return Err("missing expected_revision".into());
        }
        let patch: Self = serde_json::from_value(value).map_err(|e| e.to_string())?;
        if patch.valid() {
            Ok(patch)
        } else {
            Err("invalid web preferences patch".into())
        }
    }
    pub fn valid(&self) -> bool {
        let reset: BTreeSet<_> = self.reset.iter().copied().collect();
        self.expected_revision.is_none_or(|id| !id.is_nil())
            && (!self.set.0.is_empty() || !self.reset.is_empty())
            && reset.len() == self.reset.len()
            && reset.iter().all(|f| !self.set.0.contains_key(f))
            && self.set.valid()
    }
    pub fn apply(&self, values: &Values) -> Option<Values> {
        if !self.valid() || !values.valid() {
            return None;
        }
        let mut result = values.clone();
        for field in &self.reset {
            result.0.remove(field);
        }
        result.0.extend(self.set.0.clone());
        result.valid().then_some(result)
    }
}
fn one(v: &Value, allowed: &[&str]) -> bool {
    v.as_str().is_some_and(|s| allowed.contains(&s))
}
fn object<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a serde_json::Map<String, Value>> {
    let m = v.as_object()?;
    m.keys().all(|k| keys.contains(&k.as_str())).then_some(m)
}
fn text(v: &Value, max: usize) -> bool {
    v.as_str().is_some_and(|s| s.len() <= max)
}
fn clean(v: &Value, max: usize) -> bool {
    v.as_str().is_some_and(|s| {
        s.chars().count() <= max && !s.chars().any(|c| c <= '\u{1f}' || c == '\u{7f}')
    })
}
fn opt(m: &serde_json::Map<String, Value>, key: &str, f: impl FnOnce(&Value) -> bool) -> bool {
    m.get(key).is_none_or(f)
}
fn color(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        matches!(s.len(), 4 | 7)
            && s.starts_with('#')
            && s[1..].bytes().all(|c| c.is_ascii_hexdigit())
    })
}
fn custom(s: &str) -> bool {
    s.strip_prefix('$').is_some_and(|x| {
        !x.is_empty()
            && x.len() <= 32
            && x.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    })
}
fn list(v: &Value) -> bool {
    v.as_array()
        .is_some_and(|a| a.len() <= 32 && a.iter().all(|x| text(x, 64)))
}
const ACTIONS: &[&str] = &[
    "help",
    "detach",
    "settings",
    "open_notification_target",
    "open_notification_history",
    "reload_config",
    "open_graph",
    "stop_server",
    "workspace_picker",
    "goto",
    "new_workspace",
    "rename_workspace",
    "close_workspace",
    "new_worktree",
    "new_tab",
    "next_tab",
    "previous_tab",
    "switch_tab",
    "number_workspace",
    "number_agent",
    "rename_tab",
    "close_tab",
    "previous_workspace",
    "next_workspace",
    "move_tab_previous",
    "move_tab_next",
    "move_workspace_previous",
    "move_workspace_next",
    "previous_agent",
    "next_agent",
    "focus_agent",
    "switch_workspace",
    "open_worktree",
    "remove_worktree",
    "number_pane",
    "split_vertical",
    "split_horizontal",
    "focus_pane_left",
    "focus_pane_down",
    "focus_pane_up",
    "focus_pane_right",
    "swap_pane_left",
    "swap_pane_down",
    "swap_pane_up",
    "swap_pane_right",
    "cycle_pane_next",
    "cycle_pane_previous",
    "close_pane",
    "zoom",
    "resize_mode",
    "rename_pane",
    "copy_mode",
    "edit_scrollback",
    "toggle_sidebar",
    "remote_image_paste",
    "last_pane",
    "resize_pane_left",
    "resize_pane_down",
    "resize_pane_up",
    "resize_pane_right",
    "swap_with_focused",
    "show_subagents",
    "show_usage",
    "toggle_spaces_section",
    "toggle_agents_section",
    "focus_display",
    "display_menu",
];
const NAVIGATE: &[&str] = &[
    "navigate_workspace_up",
    "navigate_workspace_down",
    "navigate_pane_left",
    "navigate_pane_down",
    "navigate_pane_up",
    "navigate_pane_right",
    "navigate_open_menu",
    "navigate_toggle_collapse",
];
const CSS: &[&str] = &[
    "--soda-bg",
    "--soda-fg",
    "--soda-menu-bg",
    "--soda-menu-fg",
    "--soda-menu-border",
    "--soda-menu-active-bg",
    "--soda-menu-hover-bg",
    "--soda-accent",
    "--soda-accent-fg",
    "--soda-error-fg",
    "--soda-warn-fg",
    "--soda-state-blocked",
    "--soda-state-working",
    "--soda-state-done",
    "--soda-state-idle",
    "--soda-subtle-bg",
    "--soda-backdrop",
    "--soda-backdrop-strong",
    "--soda-pane-current",
    "--soda-resize-line",
];
fn keys(v: &Value) -> bool {
    let Some(m) = object(v, &["prefix", "bindings", "navigate", "commands"]) else {
        return false;
    };
    opt(m, "prefix", |v| text(v, 64))
        && [("bindings", ACTIONS), ("navigate", NAVIGATE)]
            .iter()
            .all(|(k, ids)| {
                opt(m, k, |v| {
                    v.as_object().is_some_and(|o| {
                        o.iter().all(|(k, v)| ids.contains(&k.as_str()) && list(v))
                    })
                })
            })
        && opt(m, "commands", |v| {
            v.as_object().is_some_and(|o| {
                o.len() <= 200
                    && o.iter().all(|(k, v)| {
                        let b = k.as_bytes();
                        !b.is_empty()
                            && b.len() <= 64
                            && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
                            && b.iter().all(|c| {
                                c.is_ascii_lowercase()
                                    || c.is_ascii_digit()
                                    || *c == b'_'
                                    || *c == b'-'
                            })
                            && list(v)
                    })
            })
        })
}
fn rule(v: &Value) -> bool {
    let Some(m) = object(
        v,
        &["when", "value", "ignoreCase", "fg", "bold", "dim", "hide"],
    ) else {
        return false;
    };
    let Some(when) = m.get("when").and_then(Value::as_str) else {
        return false;
    };
    let Some(value) = m.get("value") else {
        return false;
    };
    let valid_value = match when {
        "equals" | "contains" | "starts_with" => {
            value
                .as_str()
                .is_some_and(|s| s.encode_utf16().count() <= 256)
                && opt(m, "ignoreCase", Value::is_boolean)
        }
        "gt" | "lt" => value.is_number() && !m.contains_key("ignoreCase"),
        _ => false,
    };
    valid_value && style(m) && opt(m, "hide", Value::is_boolean)
}
fn style(m: &serde_json::Map<String, Value>) -> bool {
    opt(m, "fg", color) && opt(m, "bold", Value::is_boolean) && opt(m, "dim", Value::is_boolean)
}
fn rows(v: &Value, area: &str) -> bool {
    let ids: &[&str] = if area == "spaces" {
        &[
            "state_icon",
            "state_text",
            "workspace",
            "branch",
            "git_status",
            "git",
        ]
    } else {
        &[
            "state_icon",
            "state_text",
            "workspace",
            "tab",
            "pane",
            "agent",
            "name",
            "unverified",
            "terminal_title",
        ]
    };
    v.as_array().is_some_and(|rows| {
        rows.len() <= 16
            && rows.iter().all(|r| {
                r.as_array().is_some_and(|tokens| {
                    tokens.len() <= 16
                        && tokens.iter().all(|v| {
                            let Some(m) = object(v, &["token", "fg", "bold", "dim", "rules"])
                            else {
                                return false;
                            };
                            let Some(id) = m.get("token").and_then(Value::as_str) else {
                                return false;
                            };
                            (ids.contains(&id) || custom(id))
                                && style(m)
                                && opt(m, "rules", |v| {
                                    !["state_icon", "git_status", "git"].contains(&id)
                                        && v.as_array()
                                            .is_some_and(|r| r.len() <= 16 && r.iter().all(rule))
                                })
                        })
                })
            })
    })
}
fn viewer_uuid(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|s| Uuid::parse_str(s).is_ok_and(|id| !id.is_nil() && id.to_string() == s))
}
// ECMAScript String.trim whitespace; keep the browser and Rust validators equal.
fn js_trim_space(c: char) -> bool {
    matches!(c, '\u{0009}'..='\u{000d}' | '\u{0020}' | '\u{00a0}' | '\u{1680}' |
        '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' |
        '\u{205f}' | '\u{3000}' | '\u{feff}')
}
fn viewer_tabs(v: &Value) -> bool {
    v.as_array().is_some_and(|rows| {
        let mut ids = BTreeSet::new();
        rows.len() <= 128
            && rows.iter().all(|row| {
                let Some(m) = object(row, &["id", "machineId", "workspaceId", "kind", "label"])
                else {
                    return false;
                };
                if m.len() != 5 {
                    return false;
                }
                let Some(id) = m
                    .get("id")
                    .filter(|id| viewer_uuid(id))
                    .and_then(Value::as_str)
                else {
                    return false;
                };
                ids.insert(id)
                    && m.get("workspaceId").is_some_and(viewer_uuid)
                    && m.get("machineId")
                        .is_some_and(|id| id.as_str() == Some("local") || viewer_uuid(id))
                    && m.get("kind")
                        .is_some_and(|kind| one(kind, &["web-preview", "desktop", "vscode"]))
                    && m.get("label").and_then(Value::as_str).is_some_and(|label| {
                        label.encode_utf16().count() <= 120
                            && label.chars().any(|c| !js_trim_space(c))
                            && !label.chars().any(char::is_control)
                    })
            })
    })
}
fn valid_field(f: Field, v: &Value) -> bool {
    use Field::*;
    match f {
        Theme | ThemeLight | ThemeDark => one(
            v,
            &[
                "catppuccin",
                "catppuccin-latte",
                "tokyo-night",
                "tokyo-night-day",
                "dracula",
                "nord",
                "gruvbox",
                "gruvbox-light",
                "one-dark",
                "one-light",
                "solarized",
                "solarized-light",
                "kanagawa",
                "kanagawa-lotus",
                "rose-pine",
                "rose-pine-dawn",
                "vesper",
                "sodashitsu-assistant",
                "sodashitsu-assistant-dark",
            ],
        ),
        ThemeAuto
        | StatusSymbols
        | KeyboardLockInFullscreen
        | ViewTitleVisible
        | PaneAgentNameVisible
        | PaneOuterBorders
        | PaneGaps
        | TabBarAlways
        | UngroupedCollapsed
        | NotifyHintPending
        | NotifyHintDone => v.is_boolean(),
        Onboarding => v == &Value::Bool(false),
        ViewerTabs => viewer_tabs(v),
        ButtonTheme => one(v, &["none", "actions", "features"]),
        UiStyle => one(v, &["classic", "modern"]),
        PaneFrameThickness => one(v, &["thin", "default", "thick"]),
        PaneBorders => one(v, &["always", "auto", "off"]),
        TabBarPosition | DisplayBandEdge => one(v, &["top", "bottom"]),
        TabBarRightSeparator => clean(v, 8),
        TabBarRight => v.as_array().is_some_and(|a| {
            a.len() <= 16
                && a.iter().all(|x| {
                    let Some(m) = x.as_object() else {
                        return false;
                    };
                    match m.get("kind").and_then(Value::as_str) {
                        Some("zoom" | "hostname") => m.len() == 1,
                        Some("datetime") => {
                            m.len() == 2
                                && m.get("format").is_some_and(|v| {
                                    one(v, &["time", "time-seconds", "date", "date-time"])
                                })
                        }
                        Some("text") => m.len() == 2 && m.get("text").is_some_and(|v| clean(v, 80)),
                        _ => false,
                    }
                })
        }),
        ThemeOverrides => object(v, &["light", "dark"]).is_some_and(|m| {
            m.values().all(|v| {
                v.as_object().is_some_and(|o| {
                    o.iter()
                        .all(|(k, v)| CSS.contains(&k.as_str()) && text(v, 256))
                })
            })
        }),
        Keys => keys(v),
        SidebarRows => {
            object(v, &["spaces", "agents"]).is_some_and(|m| m.iter().all(|(k, v)| rows(v, k)))
        }
        WorkspaceSort => one(v, &["opened", "name"]),
        AgentSort => one(v, &["grouped", "priority"]),
        CollapsedAutoGroups => v.as_array().is_some_and(|a| {
            a.len() <= 256
                && a.iter().all(|v| text(v, 128))
                && a.iter()
                    .filter_map(Value::as_str)
                    .collect::<BTreeSet<_>>()
                    .len()
                    == a.len()
        }),
        Scrollback => v.as_str() == Some("auto") || v.as_u64().is_some_and(|n| n <= 100_000),
        NewCwdPolicy => one(v, &["follow", "home", "current", "path"]),
        NewCwdPath => v
            .as_str()
            .is_some_and(|s| s.len() <= 4096 && !s.contains('\0')),
        DisplayPanelInitial => one(v, &["open", "collapsed"]),
        DisplayPanelDock => one(v, &["right", "left", "top", "bottom", "float"]),
        Notify => object(v, &["toast", "desktop", "sound"])
            .is_some_and(|m| m.len() == 3 && m.values().all(Value::is_boolean)),
        ShellCwdTracking | WorkViewButtonVisible | ConnectionViewButtonVisible => v.is_boolean(),
        AgentHeaderActions => v.as_array().is_some_and(|a| {
            a.len() <= 32 && a.iter().all(|item| text(item, 64))
        }),
        AgentActionSettings | StatuslineSettings | SystemFooterSettings | Tui => {
            v.is_object() && serde_json::to_vec(v).is_ok_and(|b| b.len() <= 32 * 1024)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn patch_is_atomic_and_rejects_invalid_shapes() {
        let original = Values::default();
        let patch = Patch::parse(json!({"expected_revision":null,"set":{"theme":"dracula","themeAuto":false,"keys":{"bindings":{"help":[]}}},"reset":[]})).unwrap();
        let result = patch.apply(&original).unwrap();
        assert_eq!(original, Values::default());
        assert!(result.valid());
        for bad in [
            json!({"set":{},"reset":["theme"]}),
            json!({"expected_revision":null,"set":{"theme":null},"reset":[]}),
            json!({"expected_revision":null,"set":{"theme":"dracula"},"reset":["theme"]}),
            json!({"expected_revision":null,"set":{},"reset":["theme","theme"]}),
            json!({"expected_revision":null,"set":{},"reset":[]}),
            json!({"expected_revision":null,"set":{"keys":{"bindings":{"unknown":[]}}},"reset":[]}),
            json!({"expected_revision":null,"set":{"sidebarRows":{"spaces":[[{"token":"unknown"}]]}},"reset":[]}),
        ] {
            assert!(Patch::parse(bad).is_err());
        }
    }
    #[test]
    fn assistant_themes_and_invalid_values() {
        for name in ["sodashitsu-assistant", "sodashitsu-assistant-dark"] {
            let values: Values = serde_json::from_value(json!({"theme": name})).unwrap();
            assert!(values.valid());
        }
        assert!(serde_json::from_value::<Values>(json!({"theme": null})).is_err());
        assert!(serde_json::from_value::<Values>(json!({"unknown": true})).is_err());
    }
    fn viewer_row(n: usize) -> Value {
        json!({"id":format!("10000000-0000-4000-8000-{n:012x}"),
            "machineId":"local", "workspaceId":"20000000-0000-4000-8000-000000000001",
            "kind":"web-preview", "label":"preview"})
    }
    #[test]
    fn viewer_catalog_is_exact_bounded_and_uses_canonical_ids() {
        let valid = |v: Value| serde_json::from_value::<Values>(json!({"viewerTabs":v})).is_ok();
        assert!(valid(json!([])));
        assert!(valid(Value::Array((1..=128).map(viewer_row).collect())));
        assert!(!valid(Value::Array((1..=129).map(viewer_row).collect())));
        assert!(!valid(json!([viewer_row(1), viewer_row(1)])));
        for field in ["id", "machineId", "workspaceId", "kind", "label"] {
            let mut missing = viewer_row(1);
            missing.as_object_mut().unwrap().remove(field);
            assert!(!valid(json!([missing])));
        }
        let mut extra = viewer_row(1);
        extra["extra"] = json!(true);
        assert!(!valid(json!([extra])));
        for (field, value) in [
            ("id", json!("00000000-0000-0000-0000-000000000000")),
            ("workspaceId", json!("20000000-0000-4000-8000-00000000000A")),
            ("machineId", json!("elsewhere")),
            ("kind", json!("unknown")),
            ("label", json!(" \u{feff}\t")),
            ("label", json!("bad\u{0085}label")),
            ("label", json!("😀".repeat(61))),
        ] {
            let mut row = viewer_row(1);
            row[field] = value;
            assert!(!valid(json!([row])));
        }
        let mut row = viewer_row(1);
        row["label"] = json!("😀".repeat(60));
        row["machineId"] = json!("30000000-0000-4000-8000-000000000003");
        for kind in ["web-preview", "desktop", "vscode"] {
            row["kind"] = json!(kind);
            assert!(valid(json!([row.clone()])));
        }
        let patch =
            Patch::parse(json!({"expected_revision":null,"set":{"viewerTabs":[row]},"reset":[]}))
                .unwrap();
        assert!(patch.apply(&Values::default()).unwrap().valid());
    }
    #[test]
    fn json_entry_rejects_duplicates_and_budget() {
        assert!(json::parse(br#"{"theme":"nord","theme":"dracula"}"#, limits()).is_err());
        let huge = format!("{{\"newCwdPath\":\"{}\"}}", "x".repeat(MAX_BYTES));
        assert!(json::parse(huge.as_bytes(), limits()).is_err());
    }
}
