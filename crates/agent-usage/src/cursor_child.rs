//! Pure Cursor child metadata, protobuf context, and terminal turn-marker decoders.
use sodashitsu_protocol::{
    agent_report::CursorSessionId,
    agent_usage::MAX_TOKENS,
    cursor_child_report::TerminalStatus,
    json::{self, Limits},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorChildLineage {
    pub id: String,
    pub parent_id: String,
    pub root_parent_id: String,
    pub tool_call_id: String,
    pub child_type: String,
    pub created_at_ms: u64,
    pub latest_root_blob_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorChildContext {
    pub root_id: String,
    pub used: u32,
    pub max: u32,
}

fn bounded_text(value: &serde_json::Value, max: usize) -> Option<String> {
    let text = value.as_str()?;
    (!text.is_empty()
        && text.encode_utf16().count() <= max
        && !text
            .chars()
            .any(|c| c <= '\u{1f}' || ('\u{7f}'..='\u{9f}').contains(&c)))
    .then(|| text.to_owned())
}

fn decode_hex(hex: &str) -> Option<Vec<u8>> {
    if hex.is_empty() || hex.len() > 262_144 || hex.len() % 2 != 0 {
        return None;
    }
    let nibble = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    };
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        out.push((nibble(pair[0])? << 4) | nibble(pair[1])?);
    }
    Some(out)
}

/// Exact installed metadata serializer: `meta[0]` is hex-encoded UTF-8 JSON.
pub fn parse_lineage_hex(hex: &str, parent: &str, child: &str) -> Option<CursorChildLineage> {
    CursorSessionId::parse(parent)?;
    CursorSessionId::parse(child)?;
    if parent == child {
        return None;
    }
    let raw = decode_hex(hex)?;
    let text = std::str::from_utf8(&raw).ok()?;
    let value = json::parse(
        text.as_bytes(),
        Limits {
            input_bytes: 131_072,
            output_bytes: 262_144,
            max_depth: 16,
            max_nodes: 4096,
        },
    )
    .ok()?;
    let obj = value.as_object()?;
    let info = obj.get("subagentInfo")?.as_object()?;
    if obj.get("agentId")?.as_str()? != child
        || info.get("parentAgentId")?.as_str()? != parent
        || info.get("rootParentAgentId")?.as_str()? != parent
    {
        return None;
    }
    let child_type = bounded_text(info.get("typeName")?, 200)?;
    let tool_call_id = bounded_text(info.get("toolCallId")?, 128)?;
    let created_at_ms = obj
        .get("createdAt")?
        .as_u64()
        .filter(|n| *n <= MAX_TOKENS)?;
    let latest_root_blob_id = obj
        .get("latestRootBlobId")
        .and_then(|v| v.as_str())
        .filter(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        .map(str::to_owned);
    Some(CursorChildLineage {
        id: child.to_owned(),
        parent_id: parent.to_owned(),
        root_parent_id: parent.to_owned(),
        tool_call_id,
        child_type,
        created_at_ms,
        latest_root_blob_id,
    })
}

/// Installed `ConversationStateStructure.field5 -> ConversationTokenDetails.{used(1), max(2)}`.
/// Both scalar fields must be physically present; protobuf defaults are not observations.
pub fn parse_context_from_root(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() > 2 * 1024 * 1024 {
        return None;
    }
    fn read_varint(data: &[u8], at: &mut usize) -> Option<u64> {
        let mut n = 0u64;
        for i in 0..10 {
            let b = *data.get(*at)?;
            *at += 1;
            if i == 9 && b > 1 {
                return None;
            }
            n |= u64::from(b & 0x7f) << (i * 7);
            if b & 0x80 == 0 {
                return Some(n);
            }
        }
        None
    }
    fn visit<'a>(
        data: &'a [u8],
        mut f: impl FnMut(u32, u8, Option<u64>, Option<&'a [u8]>) -> Option<()>,
    ) -> Option<()> {
        let mut at = 0;
        while at < data.len() {
            let key = read_varint(data, &mut at)?;
            if key == 0 || key > u64::from(u32::MAX) {
                return None;
            }
            let wire = (key & 7) as u8;
            let tag = (key >> 3) as u32;
            if tag == 0 {
                return None;
            }
            match wire {
                0 => {
                    let v = read_varint(data, &mut at)?;
                    f(tag, wire, Some(v), None)?;
                }
                2 => {
                    let size = usize::try_from(read_varint(data, &mut at)?).ok()?;
                    if size > data.len() - at {
                        return None;
                    }
                    let slice = &data[at..at + size];
                    at += size;
                    f(tag, wire, None, Some(slice))?;
                }
                1 => {
                    at = at.checked_add(8)?;
                    if at > data.len() {
                        return None;
                    }
                    f(tag, wire, None, None)?;
                }
                5 => {
                    at = at.checked_add(4)?;
                    if at > data.len() {
                        return None;
                    }
                    f(tag, wire, None, None)?;
                }
                _ => return None,
            }
        }
        Some(())
    }
    let mut details: Option<&[u8]> = None;
    visit(bytes, |tag, wire, _, slice| {
        if tag == 5 {
            if wire != 2 || details.is_some() {
                return None;
            }
            details = slice;
        }
        Some(())
    })?;
    let details = details?;
    let mut used: Option<u32> = None;
    let mut max: Option<u32> = None;
    visit(details, |tag, wire, varint, _| {
        if tag != 1 && tag != 2 {
            return Some(());
        }
        if wire != 0 {
            return None;
        }
        let val = u32::try_from(varint?).ok()?;
        if tag == 1 {
            if used.is_some() {
                return None;
            }
            used = Some(val);
        } else {
            if max.is_some() {
                return None;
            }
            max = Some(val);
        }
        Some(())
    })?;
    let (used, max) = (used?, max?);
    (max > 0).then_some((used, max))
}

/// Only an actual last, complete child JSONL turn marker proves terminal state.
pub fn parse_terminal_marker(tail: &[u8]) -> Option<TerminalStatus> {
    if !tail.ends_with(b"\n") {
        return None;
    }
    let text = std::str::from_utf8(tail).ok()?;
    let last = text.trim_end_matches(['\r', '\n']).rsplit('\n').next()?;
    let row = crate::parse_line(last.as_bytes())?;
    if row["type"].as_str()? != "turn_ended" {
        return None;
    }
    match row["status"].as_str()? {
        "success" => Some(TerminalStatus::Completed),
        "aborted" => Some(TerminalStatus::Aborted),
        "error" => Some(TerminalStatus::Error),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lineage_hex_protobuf_context_and_terminal_marker_match_contract() {
        let parent = "11111111-1111-4111-8111-111111111111";
        let child = "22222222-2222-4222-8222-222222222222";
        let root_id = "ab".repeat(32);
        let raw = json!({
            "agentId": child,
            "createdAt": 1700000000000u64,
            "latestRootBlobId": root_id,
            "subagentInfo": {
                "parentAgentId": parent,
                "rootParentAgentId": parent,
                "toolCallId": "call_1",
                "typeName": "explore"
            }
        })
        .to_string();
        let hex: String = raw.as_bytes().iter().map(|b| format!("{b:02x}")).collect();
        let lineage = parse_lineage_hex(&hex, parent, child).unwrap();
        assert_eq!(lineage.child_type, "explore");
        assert_eq!(lineage.tool_call_id, "call_1");
        assert_eq!(
            lineage.latest_root_blob_id.as_deref(),
            Some(root_id.as_str())
        );
        assert!(parse_lineage_hex(&hex, child, child).is_none());

        // Protobuf: field 5 (tag=5, wire=2 -> 0x2a), len=4, field 1=100 (0x08 0x64), field 2=200 (0x10 0xc8 0x01)
        let proto = [0x2au8, 5, 0x08, 100, 0x10, 0xc8, 0x01];
        assert_eq!(parse_context_from_root(&proto), Some((100, 200)));
        // Missing field 2 fails closed.
        assert_eq!(parse_context_from_root(&[0x2au8, 2, 0x08, 100]), None);
        // Zero max fails closed.
        assert_eq!(
            parse_context_from_root(&[0x2au8, 4, 0x08, 100, 0x10, 0]),
            None
        );

        assert_eq!(
            parse_terminal_marker(
                b"{\"type\":\"assistant\"}\n{\"type\":\"turn_ended\",\"status\":\"success\"}\n"
            ),
            Some(TerminalStatus::Completed)
        );
        // Missing trailing newline or later message invalidates terminal marker.
        assert_eq!(
            parse_terminal_marker(b"{\"type\":\"turn_ended\",\"status\":\"success\"}"),
            None
        );
        assert_eq!(
            parse_terminal_marker(
                b"{\"type\":\"turn_ended\",\"status\":\"success\"}\n{\"type\":\"user\"}\n"
            ),
            None
        );
    }
}
