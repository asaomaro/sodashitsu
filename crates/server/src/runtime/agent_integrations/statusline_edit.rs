//! Byte-indexed port of statusLineEdit; validate the entire JSON before scanning.
use serde_json::Value;
use sodashitsu_protocol::json::{self, Limits};

#[derive(Debug, Clone)]
pub struct Member {
    pub key: String,
    pub key_start: usize,
    pub key_end: usize,
    pub value_start: usize,
    pub value_end: usize,
}
#[derive(Debug)]
pub struct Object {
    pub open: usize,
    pub close: usize,
    pub members: Vec<Member>,
}
fn ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}
fn space(b: &[u8], i: &mut usize) {
    while *i < b.len() && ws(b[*i]) {
        *i += 1;
    }
}
fn string(b: &[u8], i: &mut usize) -> Result<String, ()> {
    let start = *i;
    if b.get(*i) != Some(&b'"') {
        return Err(());
    }
    *i += 1;
    while *i < b.len() {
        match b[*i] {
            b'\\' => *i += 2,
            b'"' => {
                *i += 1;
                return serde_json::from_slice(&b[start..*i]).map_err(|_| ());
            }
            _ => *i += 1,
        }
    }
    Err(())
}
fn value_end(b: &[u8], i: &mut usize) -> Result<(), ()> {
    match b.get(*i).copied() {
        Some(b'"') => {
            string(b, i)?;
        }
        Some(b'{') | Some(b'[') => {
            let mut stack = vec![if b[*i] == b'{' { b'}' } else { b']' }];
            *i += 1;
            while *i < b.len() && !stack.is_empty() {
                match b[*i] {
                    b'"' => {
                        string(b, i)?;
                        continue;
                    }
                    b'{' => stack.push(b'}'),
                    b'[' => stack.push(b']'),
                    b'}' | b']' => {
                        if stack.pop() != Some(b[*i]) {
                            return Err(());
                        }
                    }
                    _ => {}
                }
                *i += 1;
            }
            if !stack.is_empty() {
                return Err(());
            }
        }
        Some(_) => {
            while *i < b.len() && !ws(b[*i]) && !matches!(b[*i], b',' | b'}' | b']') {
                *i += 1;
            }
        }
        None => return Err(()),
    }
    Ok(())
}
pub fn scan(text: &str) -> Result<Object, ()> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let root = json::parse(
        body.as_bytes(),
        Limits {
            input_bytes: 256 * 1024,
            max_depth: 32,
            max_nodes: 16384,
            ..Limits::default()
        },
    )
    .map_err(|_| ())?;
    if !root.is_object() {
        return Err(());
    }
    let b = text.as_bytes();
    let mut i = text.len() - body.len();
    space(b, &mut i);
    let open = i;
    if b.get(i) != Some(&b'{') {
        return Err(());
    }
    i += 1;
    let mut members = Vec::new();
    loop {
        space(b, &mut i);
        if b.get(i) == Some(&b'}') {
            return Ok(Object {
                open,
                close: i,
                members,
            });
        }
        let key_start = i;
        let key = string(b, &mut i)?;
        let key_end = i;
        space(b, &mut i);
        if b.get(i) != Some(&b':') {
            return Err(());
        }
        i += 1;
        space(b, &mut i);
        let value_start = i;
        value_end(b, &mut i)?;
        members.push(Member {
            key,
            key_start,
            key_end,
            value_start,
            value_end: i,
        });
        space(b, &mut i);
        match b.get(i) {
            Some(b',') => i += 1,
            Some(b'}') => {
                return Ok(Object {
                    open,
                    close: i,
                    members,
                });
            }
            _ => return Err(()),
        }
    }
}
pub fn replace(text: &str, m: &Member, value: &str) -> String {
    format!(
        "{}{}{}",
        &text[..m.value_start],
        value,
        &text[m.value_end..]
    )
}
pub fn remove(text: &str, obj: &Object, index: usize) -> String {
    let m = &obj.members[index];
    if index > 0 {
        format!(
            "{}{}",
            &text[..obj.members[index - 1].value_end],
            &text[m.value_end..]
        )
    } else if obj.members.len() > 1 {
        format!(
            "{}{}",
            &text[..m.key_start],
            &text[obj.members[1].key_start..]
        )
    } else {
        format!("{}{}", &text[..obj.open + 1], &text[obj.close..])
    }
}
fn unit(text: &str) -> Option<&str> {
    if !text.contains('\n') {
        return None;
    }
    for line in text.split('\n').skip(1) {
        let n = line
            .bytes()
            .take_while(|c| matches!(c, b' ' | b'\t'))
            .count();
        if n > 0 && n < line.len() && !line.as_bytes()[n].is_ascii_whitespace() {
            return Some(&line[..n]);
        }
    }
    Some("  ")
}
fn eol(text: &str) -> &str {
    match text.find('\n') {
        Some(i) if i > 0 && text.as_bytes()[i - 1] == b'\r' => "\r\n",
        _ => "\n",
    }
}
fn indent(text: &str, pos: usize) -> &str {
    let start = text[..pos].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[start..pos];
    let n = line
        .bytes()
        .take_while(|c| matches!(c, b' ' | b'\t'))
        .count();
    &line[..n]
}
fn render(value: &Value, unit: &str, base: &str, eol: &str) -> Result<String, ()> {
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(unit.as_bytes());
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    serde::Serialize::serialize(value, &mut serializer).map_err(|_| ())?;
    let s = String::from_utf8(out).map_err(|_| ())?;
    Ok(s.split('\n')
        .enumerate()
        .map(|(i, line)| {
            if i == 0 {
                line.to_owned()
            } else {
                format!("{base}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join(eol))
}
pub fn append(text: &str, obj: &Object, key: &str, value: &Value) -> Result<String, ()> {
    let key = serde_json::to_string(key).map_err(|_| ())?;
    let u = unit(text);
    let eol = eol(text);
    if let Some(last) = obj.members.last() {
        let prev = if obj.members.len() > 1 {
            obj.members[obj.members.len() - 2].value_end
        } else {
            obj.open + 1
        };
        let lead = text[prev..last.key_start].replacen(',', "", 1);
        let colon = &text[last.key_end..last.value_start];
        let body = match u {
            Some(u) => render(value, u, indent(text, last.key_start), eol)?,
            None => serde_json::to_string(value).map_err(|_| ())?,
        };
        return Ok(format!(
            "{},{}{}{}{}{}",
            &text[..last.value_end],
            lead,
            key,
            colon,
            body,
            &text[last.value_end..]
        ));
    }
    match u {
        None => Ok(format!(
            "{}{}: {}{}",
            &text[..obj.open + 1],
            key,
            serde_json::to_string(value).map_err(|_| ())?,
            &text[obj.close..]
        )),
        Some(u) => Ok(format!(
            "{}{eol}{u}{key}: {}{eol}{}",
            &text[..obj.open + 1],
            render(value, u, u, eol)?,
            &text[obj.close..]
        )),
    }
}

/// Construct the installed value from the validated current setting; unsupported
/// shapes never become a replacement. `None` means an absent member.
pub fn installed_value(
    text: &str,
    obj: &Object,
    command: &str,
) -> Result<(Option<String>, Option<String>, Value), ()> {
    let member = obj.members.iter().find(|m| m.key == "statusLine");
    let (original_text, original_command, mut value) = if let Some(m) = member {
        let raw = &text[m.value_start..m.value_end];
        let mut value: Value = serde_json::from_str(raw).map_err(|_| ())?;
        let object = value.as_object_mut().ok_or(())?;
        if object.get("type").and_then(Value::as_str) != Some("command") {
            return Err(());
        }
        let command = object
            .get("command")
            .and_then(Value::as_str)
            .ok_or(())?
            .to_owned();
        (Some(raw.to_owned()), Some(command), value)
    } else {
        (None, None, serde_json::json!({"type":"command"}))
    };
    value
        .as_object_mut()
        .ok_or(())?
        .insert("command".into(), Value::String(command.to_owned()));
    Ok((original_text, original_command, value))
}
pub fn put(text: &str, obj: &Object, value: &Value) -> Result<String, ()> {
    if let Some(m) = obj.members.iter().find(|m| m.key == "statusLine") {
        let body = match unit(text) {
            Some(u) => render(value, u, indent(text, m.key_start), eol(text))?,
            None => serde_json::to_string(value).map_err(|_| ())?,
        };
        Ok(replace(text, m, &body))
    } else {
        append(text, obj, "statusLine", value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn lexical_edit_preserves_other_bytes() {
        let s = "\u{feff}{\r\n\t\"other\" : {\"escaped\":\"}\\\"\"}\r\n}\r\n";
        let o = scan(s).unwrap();
        let added = append(
            s,
            &o,
            "statusLine",
            &json!({"type":"command","command":"echo hi"}),
        )
        .unwrap();
        let o = scan(&added).unwrap();
        let i = o
            .members
            .iter()
            .position(|m| m.key == "statusLine")
            .unwrap();
        assert_eq!(remove(&added, &o, i), s);
        let m = &o.members[i];
        assert!(replace(&added, m, "null").contains("\"statusLine\" : null"));
    }
    #[test]
    fn duplicate_keys_rejected() {
        assert!(scan("{\"x\":1,\"x\":2}").is_err());
    }
    #[test]
    fn command_required_and_empty_is_actual() {
        let s = r#"{"statusLine":{"type":"command","command":"","padding":4},"other":true}"#;
        let o = scan(s).unwrap();
        let (raw, cmd, next) = installed_value(s, &o, "sodactl statusline-run").unwrap();
        assert_eq!(cmd.as_deref(), Some(""));
        assert_eq!(next["padding"], 4);
        assert_eq!(
            raw.as_deref(),
            Some(r#"{"type":"command","command":"","padding":4}"#)
        );
        let bad = r#"{"statusLine":{"type":"prompt"}}"#;
        assert!(installed_value(bad, &scan(bad).unwrap(), "x").is_err());
    }
}
