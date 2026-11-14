use super::{fields::Fields, unicode::has_forbidden_units, *};
use sodashitsu_protocol::raw_json::{Kind, RawJson, parse_raw};
use std::collections::BTreeSet;
type Result<T> = std::result::Result<T, String>;
fn at(path: &str, message: impl fmt::Display) -> String {
    format!(
        "{}: {message}",
        if path.is_empty() { "(全体)" } else { path }
    )
}
fn wrong(path: &str, kind: &str) -> String {
    at(path, format!("型が違います（{kind} にしてください）"))
}
fn object<'a>(raw: Option<RawJson<'a>>, path: &str) -> Result<Fields<'a>> {
    raw.and_then(Fields::new)
        .ok_or_else(|| wrong(path, "object"))
}
fn array<'a>(raw: Option<RawJson<'a>>, path: &str) -> Result<Vec<RawJson<'a>>> {
    let raw = raw
        .filter(|r| r.kind() == Kind::Array)
        .ok_or_else(|| wrong(path, "array"))?;
    let mut out = Vec::new();
    raw.visit_array_values(|v| out.push(v))
        .expect("validated raw array");
    Ok(out)
}
fn text(raw: Option<RawJson<'_>>, path: &str) -> Result<Utf16String> {
    raw.and_then(|r| r.string_utf16(FILE_BYTES).ok())
        .ok_or_else(|| wrong(path, "string"))
}
fn boolean(raw: RawJson<'_>, path: &str) -> Result<bool> {
    match raw.as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(wrong(path, "boolean")),
    }
}
fn optional_bool(fields: &Fields<'_>, key: &str, path: &str) -> Result<Option<bool>> {
    fields
        .get(key)
        .map(|r| boolean(r, &format!("{path}.{key}")))
        .transpose()
}
fn strict(fields: &Fields<'_>, allowed: &[&str], path: &str) -> Result<()> {
    let names = fields.unknown_names(allowed);
    if names.is_empty() {
        Ok(())
    } else {
        Err(at(
            path,
            format!("知らない項目です（{}）", names.join(", ")),
        ))
    }
}
fn length(
    value: &Utf16String,
    min: usize,
    max: usize,
    path: &str,
    small: &str,
    big: &str,
) -> Result<()> {
    let count = char::decode_utf16(value.units().iter().copied()).count();
    if count < min {
        Err(at(path, small))
    } else if count > max {
        Err(at(path, big))
    } else {
        Ok(())
    }
}
#[derive(Clone, Copy)]
enum Identifier {
    Entry,
    View,
    Display,
}
fn identifier(raw: Option<RawJson<'_>>, path: &str, kind: Identifier) -> Result<String> {
    let text = text(raw, path)?;
    let u = text.units();
    let alpha = |c: u16| c <= 127 && (c as u8).is_ascii_alphanumeric();
    let display = matches!(kind, Identifier::Display);
    let valid = if display {
        (1..=32).contains(&u.len()) && u.iter().all(|&c| alpha(c) || c == 45 || c == 95)
    } else {
        (1..=64).contains(&u.len())
            && u[0] <= 127
            && lower_or_digit(u[0])
            && u.iter()
                .all(|&c| c <= 127 && (lower_or_digit(c) || c == 45 || c == 95))
    };
    if !valid {
        return Err(at(
            path,
            if display {
                "Invalid string: must match pattern /^[A-Za-z0-9_-]{1,32}$/"
            } else if matches!(kind, Identifier::Entry) {
                "id は小文字・数字・-・_ の 1〜64 文字（先頭は小文字か数字）にしてください"
            } else {
                "Invalid string: must match pattern /^[a-z0-9][a-z0-9_-]{0,63}$/"
            },
        ));
    }
    Ok(text.to_string_strict().expect("ASCII identifier"))
}
fn lower_or_digit(c: u16) -> bool {
    c <= 127 && ((c as u8).is_ascii_lowercase() || (c as u8).is_ascii_digit())
}
fn title(raw: Option<RawJson<'_>>, path: &str) -> Result<Utf16String> {
    let t = text(raw, path)?;
    length(
        &t,
        1,
        80,
        path,
        "Too small: expected string to have >=1 characters",
        "Too big: expected string to have <=80 characters",
    )?;
    if has_forbidden_units(t.units()) {
        return Err(at(path, "Invalid input"));
    }
    Ok(t)
}
fn enum_value(
    raw: Option<RawJson<'_>>,
    values: &[&'static str],
    path: &str,
    custom: Option<&str>,
) -> Result<&'static str> {
    if let Some(found) = raw.and_then(|r| values.iter().copied().find(|v| r.string_matches(v))) {
        return Ok(found);
    }
    Err(at(
        path,
        custom.map(str::to_owned).unwrap_or_else(|| {
            format!(
                "Invalid option: expected one of {}",
                values
                    .iter()
                    .map(|s| format!("\"{s}\""))
                    .collect::<Vec<_>>()
                    .join("|")
            )
        }),
    ))
}
fn unique_array(
    raw: Option<RawJson<'_>>,
    values: &[&'static str],
    min: usize,
    max: usize,
    path: &str,
) -> Result<Vec<&'static str>> {
    let raw = array(raw, path)?;
    let out = raw
        .iter()
        .enumerate()
        .map(|(i, &r)| enum_value(Some(r), values, &format!("{path}[{i}]"), None))
        .collect::<Result<Vec<_>>>()?;
    if out.len() < min {
        return Err(at(
            path,
            format!("Too small: expected array to have >={min} items"),
        ));
    }
    if out.len() > max {
        return Err(at(
            path,
            format!("Too big: expected array to have <={max} items"),
        ));
    }
    if out.iter().collect::<BTreeSet<_>>().len() != out.len() {
        return Err(at(path, "Invalid input"));
    }
    Ok(out)
}
fn tab_view(raw: RawJson<'_>, path: &str) -> Result<TabView> {
    let f = object(Some(raw), path)?;
    let title = title(f.get("title"), &format!("{path}.title"))?;
    let display = identifier(
        f.get("display"),
        &format!("{path}.display"),
        Identifier::Display,
    )?;
    let mobile_display = f
        .get("mobileDisplay")
        .map(|r| {
            identifier(
                Some(r),
                &format!("{path}.mobileDisplay"),
                Identifier::Display,
            )
        })
        .transpose()?;
    let terminal_display = f
        .get("terminalDisplay")
        .map(|r| {
            identifier(
                Some(r),
                &format!("{path}.terminalDisplay"),
                Identifier::Display,
            )
        })
        .transpose()?;
    let requires_project = optional_bool(&f, "requiresProject", path)?;
    strict(
        &f,
        &[
            "title",
            "display",
            "mobileDisplay",
            "terminalDisplay",
            "requiresProject",
        ],
        path,
    )?;
    Ok(TabView {
        title,
        display,
        mobile_display,
        terminal_display,
        requires_project,
    })
}
fn view(raw: RawJson<'_>, path: &str) -> Result<ViewDefinition> {
    let f = object(Some(raw), path)?;
    let id = identifier(f.get("id"), &format!("{path}.id"), Identifier::View)?;
    let assistant = optional_bool(&f, "assistant", path)?;
    let title = title(f.get("title"), &format!("{path}.title"))?;
    let placements = unique_array(
        f.get("placements"),
        &[
            "right",
            "left",
            "top",
            "bottom",
            "float",
            "band-top",
            "band-bottom",
        ],
        1,
        7,
        &format!("{path}.placements"),
    )?;
    let requires_project = optional_bool(&f, "requiresProject", path)?;
    let terminal = f
        .get("terminal")
        .map(|r| {
            let p = format!("{path}.terminal");
            let t = object(Some(r), &p)?;
            let value = enum_value(
                t.get("format"),
                &["text", "markdown", "html"],
                &format!("{p}.format"),
                None,
            )?;
            strict(&t, &["format"], &p)?;
            Ok::<_, String>(value)
        })
        .transpose()?;
    let targets = f
        .get("targets")
        .map(|r| unique_array(Some(r), &["tab", "pane"], 1, 2, &format!("{path}.targets")))
        .transpose()?;
    strict(
        &f,
        &[
            "id",
            "assistant",
            "title",
            "placements",
            "requiresProject",
            "terminal",
            "targets",
        ],
        path,
    )?;
    Ok(ViewDefinition {
        id,
        assistant,
        title,
        placements,
        requires_project,
        terminal,
        targets,
    })
}
fn views(raw: RawJson<'_>, path: &str) -> Result<Vec<ViewDefinition>> {
    let out = array(Some(raw), path)?
        .into_iter()
        .enumerate()
        .map(|(i, r)| view(r, &format!("{path}[{i}]")))
        .collect::<Result<Vec<_>>>()?;
    if out.len() > 16 {
        return Err(at(path, "Too big: expected array to have <=16 items"));
    }
    if out.iter().map(|v| &v.id).collect::<BTreeSet<_>>().len() != out.len() {
        return Err(at(path, "Invalid input"));
    }
    Ok(out)
}
fn js_space(unit: u16) -> bool {
    matches!(unit,9..=13|32|0xa0|0x1680|0x2000..=0x200a|0x2028|0x2029|0x202f|0x205f|0x3000|0xfeff)
}
fn entry(raw: RawJson<'_>, path: &str, flavor: PathFlavor) -> Result<Entry> {
    let f = object(Some(raw), path)?;
    let id = identifier(f.get("id"), &format!("{path}.id"), Identifier::Entry)?;
    let command = text(f.get("command"), &format!("{path}.command"))?;
    length(
        &command,
        1,
        1024,
        &format!("{path}.command"),
        "空のコマンドは使えません",
        "コマンドは 1024 文字までです",
    )?;
    if command.units().first().is_some_and(|&u| js_space(u))
        || command.units().last().is_some_and(|&u| js_space(u))
    {
        return Err(at(
            &format!("{path}.command"),
            "コマンドの前後に空白は使えません",
        ));
    }
    if has_forbidden_units(command.units()) {
        return Err(at(
            &format!("{path}.command"),
            "コマンドに使えない文字（制御文字・見えない文字・U+0020 以外の空白など）が含まれます",
        ));
    }
    let description=f.get("description").map(|r|{let p=format!("{path}.description");let t=text(Some(r),&p)?;length(&t,0,200,&p,"","説明は 200 文字までです")?;if has_forbidden_units(t.units()){return Err(at(&p,"説明に使えない文字（制御文字・見えない文字・U+0020 以外の空白など）が含まれます"));}Ok(t)}).transpose()?.filter(|t|!t.units().is_empty());
    let tab_view = f
        .get("tabView")
        .map(|r| tab_view(r, &format!("{path}.tabView")))
        .transpose()?;
    let views = f
        .get("views")
        .map(|r| views(r, &format!("{path}.views")))
        .transpose()?;
    let enabled = optional_bool(&f, "enabled", path)?.unwrap_or(true);
    let allow = f
        .get("allow")
        .map(|r| {
            array(Some(r), &format!("{path}.allow"))?
                .into_iter()
                .enumerate()
                .map(|(i, r)| {
                    let value = enum_value(
                        Some(r),
                        &["script-html", "agent-start", "desktop-agent"],
                        &format!("{path}.allow[{i}]"),
                        Some("知らない許可の値です"),
                    )?;
                    Ok(match value {
                        "script-html" => Allow::ScriptHtml,
                        "agent-start" => Allow::AgentStart,
                        _ => Allow::DesktopAgent,
                    })
                })
                .collect::<Result<Vec<_>>>()
        })
        .transpose()?
        .unwrap_or_default();
    let on_unresponsive = if let Some(r) = f.get("onUnresponsive") {
        match enum_value(
            Some(r),
            &["pass", "block"],
            &format!("{path}.onUnresponsive"),
            Some("onUnresponsive は pass か block にしてください"),
        )? {
            "block" => Unresponsive::Block,
            _ => Unresponsive::Pass,
        }
    } else {
        Unresponsive::Pass
    };
    let cwd = f
        .get("cwd")
        .map(|r| {
            let p = format!("{path}.cwd");
            let t = text(Some(r), &p)?;
            length(&t, 1, 1024, &p, "cwd が空です", "cwd は 1024 文字までです")?;
            if !flavor.is_absolute(&t) {
                return Err(at(&p, "cwd は絶対パスにしてください"));
            }
            if has_forbidden_units(t.units()) {
                return Err(at(&p, "cwd に使えない文字が含まれます"));
            }
            Ok(t)
        })
        .transpose()?;
    strict(
        &f,
        &[
            "id",
            "command",
            "description",
            "tabView",
            "views",
            "enabled",
            "allow",
            "onUnresponsive",
            "cwd",
        ],
        path,
    )?;
    Ok(Entry {
        id,
        command,
        description,
        enabled,
        allow,
        tab_view,
        views,
        on_unresponsive,
        cwd,
    })
}
pub(super) fn parse(text: &str, flavor: PathFlavor, scope: Scope) -> ConfigLoad {
    let raw = match parse_raw(text) {
        Ok(r) => r,
        Err(_) => return ConfigLoad::rejected("JSON として読めません"),
    };
    let parsed = (|| {
        let f = object(Some(raw), "")?;
        let mut entries = array(f.get("extensions"), "extensions")?
            .into_iter()
            .enumerate()
            .map(|(i, r)| entry(r, &format!("extensions[{i}]"), flavor))
            .collect::<Result<Vec<_>>>()?;
        if entries.len() > 16 {
            return Err(at("extensions", "拡張は 16 件までです"));
        }
        strict(&f, &["extensions"], "")?;
        let mut seen = BTreeSet::new();
        for (i, e) in entries.iter_mut().enumerate() {
            if !seen.insert(e.id.clone()) {
                return Err(at(&format!("extensions[{i}].id"), "id が重複しています"));
            }
            if e.allow
                .iter()
                .map(|a| a.as_str())
                .collect::<BTreeSet<_>>()
                .len()
                != e.allow.len()
            {
                return Err(at(
                    &format!("extensions[{i}].allow"),
                    "同じ値が重複しています",
                ));
            }
            if scope == Scope::Project && e.cwd.is_some() {
                return Err(at(
                    &format!("extensions[{i}].cwd"),
                    "プロジェクトの設定には cwd を書けません",
                ));
            }
            e.allow.sort_by_key(|a| a.as_str());
        }
        Ok(entries.into_iter().map(ValidatedEntry).collect())
    })();
    match parsed {
        Ok(entries) => ConfigLoad {
            entries,
            ..ConfigLoad::default()
        },
        Err(problem) => ConfigLoad::rejected(problem),
    }
}
