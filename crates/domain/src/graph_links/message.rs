use super::{
    Error, Rule,
    trigger::{DeliveryKind, TriggerLink},
};
use std::{
    collections::VecDeque,
    iter::{Peekable, once, repeat_n},
    ops::RangeInclusive,
};
use uuid::Uuid;

const OUTPUT: &str = "{output}";
const OUTPUT_BYTES: usize = 256 * 1024;
const DELIVERY_BYTES: usize = 1024 * 1024;

impl TriggerLink<'_> {
    /// Builds the body for a currently supported local delivery rule.
    pub fn delivery_text(
        &self,
        label: &str,
        lines: &[&str],
        delivery_bytes: usize,
    ) -> Result<String, Error> {
        match self.delivery_kind() {
            Some(DeliveryKind::Completion | DeliveryKind::ApprovalTrigger) => {
                self.trigger_text(lines, delivery_bytes)
            }
            Some(DeliveryKind::ApprovalNotice | DeliveryKind::ApprovalDelegation) => {
                let count = self.delivery_output_lines().ok_or(Error::Invalid)?;
                let footer = "\n\n返答は利用者が行います（あなたは答えないでください）。";
                self.approval_notice(label, lines, count, footer, delivery_bytes)
                    .map(|(text, _)| text)
            }
            None => Err(Error::Invalid),
        }
    }

    /// Returns the delivered text and its history-safe prefix length in bytes.
    pub fn delegated_approval_text(
        &self,
        label: &str,
        lines: &[&str],
        request_id: Uuid,
        delivery_bytes: usize,
    ) -> Result<(String, usize), Error> {
        if request_id.is_nil() || self.delivery_kind() != Some(DeliveryKind::ApprovalDelegation) {
            return Err(Error::Invalid);
        }
        let count = self.delivery_output_lines().ok_or(Error::Invalid)?;
        let footer = format!(
            "\n\n`sodactl agent reply-approval {request_id} approve` で承認し、\n`sodactl agent reply-approval {request_id} cancel` で取り消せます。どちらか一度だけ返答できます。"
        );
        self.approval_notice(label, lines, count, &footer, delivery_bytes)
    }

    fn approval_notice(
        &self,
        label: &str,
        lines: &[&str],
        count: usize,
        footer: &str,
        budget: usize,
    ) -> Result<(String, usize), Error> {
        let mut name = inline_name(label);
        let endpoint = self.identity().from;
        let pane = endpoint.to_string();
        if name.trim().is_empty() {
            let pane_id = match endpoint {
                super::Endpoint::Local(pane_id) | super::Endpoint::Remote { pane_id, .. } => {
                    pane_id
                }
            };
            name = format!("pane {}", &pane_id.to_string()[..8]);
        }
        let mut body =
            format!("配下 {name}（{pane}）が承認待ちです。画面の末尾（{count} 行）:\n\n");
        let remaining = budget
            .min(DELIVERY_BYTES)
            .checked_sub(body.len() + footer.len())
            .ok_or(Error::Limit)?;
        body.push_str(&output_text(
            lines,
            lines.len().saturating_sub(count),
            remaining.min(OUTPUT_BYTES),
        ));
        let history_end = body.len();
        body.push_str(footer);
        Ok((body, history_end))
    }

    /// Assembles a normal trigger, before a caller checks and admits its delivery.
    pub fn trigger_text(&self, lines: &[&str], delivery_bytes: usize) -> Result<String, Error> {
        let Rule::Trigger {
            prompt,
            output_lines,
            ..
        } = &self.link.rule
        else {
            return Err(Error::Invalid);
        };
        let lines_to_keep = usize::from(output_lines.unwrap_or(0));
        let start = lines.len().saturating_sub(lines_to_keep);
        build_text(prompt, lines, start, delivery_bytes.min(DELIVERY_BYTES))
    }
}

pub(super) fn inline_name(label: &str) -> String {
    let mut name = String::new();
    let mut in_break = false;
    copy_plain(label.chars().map(|ch| (0, ch)), |_, ch| {
        if matches!(ch, '\n' | '\t') {
            if !in_break {
                name.push(' ');
            }
            in_break = true;
        } else {
            name.push(ch);
            in_break = false;
        }
    });
    name
}

fn build_text(prompt: &str, lines: &[&str], first: usize, budget: usize) -> Result<String, Error> {
    // Only explicit slots in the saved template interpolate. Removing control
    // characters must not make a new slot.
    let spans: Vec<&str> = prompt.split(OUTPUT).collect();
    let mut parts = vec![String::new(); spans.len()];
    let chars = spans
        .into_iter()
        .enumerate()
        .flat_map(|(part, span)| span.chars().map(move |ch| (part, ch)));
    copy_plain(chars, |part, ch| parts[part].push(ch));
    let slots = parts.len() - 1;
    let fixed: usize = parts.iter().map(String::len).sum();
    let remaining = budget.checked_sub(fixed).ok_or(Error::Limit)?;
    let text = if let Some(per_slot) = remaining.checked_div(slots) {
        let output = output_text(lines, first, per_slot.min(OUTPUT_BYTES));
        parts.join(&output)
    } else {
        let mut prompt = parts.into_iter().next().unwrap_or_default();
        if prompt.trim().is_empty() {
            output_text(lines, first, budget.min(OUTPUT_BYTES))
        } else {
            let output = output_text(lines, first, remaining.saturating_sub(2).min(OUTPUT_BYTES));
            if !output.is_empty() {
                prompt.push_str("\n\n");
                prompt.push_str(&output);
            }
            prompt
        }
    };
    if text.trim().is_empty() {
        return Err(Error::Invalid);
    }
    Ok(text)
}

fn output_text(lines: &[&str], first: usize, budget: usize) -> String {
    if budget == 0 || first >= lines.len() {
        return String::new();
    }
    // One extra byte preserves whether the first retained character starts a row.
    let mut output = Suffix::new(budget + 1);
    let mut spaces = Suffix::new(budget + 1);
    let mut breaks = 0;
    let chars = lines
        .iter()
        .enumerate()
        .flat_map(|(row, line)| line.chars().chain(once('\n')).map(move |ch| (row, ch)));
    copy_plain(chars, |row, ch| {
        if row < first {
            return;
        }
        match ch {
            '\n' => {
                spaces.clear();
                if output.total != 0 {
                    breaks += 1;
                }
            }
            ' ' | '\t' => spaces.extend(&[ch as u8]),
            ch => {
                output.line_breaks(breaks);
                breaks = 0;
                output.append(&mut spaces);
                output.extend(ch.encode_utf8(&mut [0; 4]).as_bytes());
            }
        }
    });
    output.render(budget)
}

struct Suffix {
    bytes: VecDeque<u8>,
    total: usize,
    capacity: usize,
}

impl Suffix {
    fn new(capacity: usize) -> Self {
        Self {
            bytes: VecDeque::new(),
            total: 0,
            capacity,
        }
    }

    fn clear(&mut self) {
        self.total = 0;
        self.bytes.clear();
    }

    fn extend(&mut self, bytes: &[u8]) {
        let keep = bytes.len().min(self.capacity);
        self.add_length(bytes.len(), keep);
        self.bytes.extend(&bytes[bytes.len() - keep..]);
    }

    fn line_breaks(&mut self, count: usize) {
        let keep = count.min(self.capacity);
        self.add_length(count, keep);
        self.bytes.extend(repeat_n(b'\n', keep));
    }

    fn add_length(&mut self, appended: usize, retained: usize) {
        self.total += appended;
        let evict = (self.bytes.len() + retained).saturating_sub(self.capacity);
        self.bytes.drain(..evict);
    }

    fn append(&mut self, other: &mut Self) {
        self.total += other.total - other.bytes.len();
        self.extend(other.bytes.make_contiguous());
        other.clear();
    }

    fn render(mut self, budget: usize) -> String {
        let bytes = self.bytes.make_contiguous();
        if self.total <= budget {
            return String::from_utf8(bytes.to_vec()).expect("entire UTF-8 suffix");
        }
        let marker_bytes = omission(self.total).len();
        let marker_fits = marker_bytes <= budget;
        let room = if marker_fits {
            budget - marker_bytes
        } else {
            budget
        };
        let mut start = bytes.len() - room;
        while bytes.get(start).is_some_and(|byte| byte & 0xc0 == 0x80) {
            start += 1;
        }
        if bytes[start - 1] != b'\n'
            && let Some(end) = bytes[start..].iter().position(|&byte| byte == b'\n')
            && start + end + 1 < bytes.len()
        {
            start += end + 1;
        }
        let mut output = if marker_fits {
            omission(self.total - (bytes.len() - start))
        } else {
            String::new()
        };
        output.push_str(std::str::from_utf8(&bytes[start..]).expect("retained UTF-8 suffix"));
        output
    }
}

fn omission(bytes: usize) -> String {
    format!("（画面の末尾が長いので、先頭の {bytes} バイトを省きました）\n")
}

#[cfg(test)]
fn plain_text(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    copy_plain(text.chars().map(|ch| (0, ch)), |_, ch| clean.push(ch));
    clean
}

fn copy_plain(chars: impl Iterator<Item = (usize, char)>, mut output: impl FnMut(usize, char)) {
    let mut chars = chars.peekable();
    while let Some((row, ch)) = chars.next() {
        match ch {
            '\n' | '\t' => output(row, ch),
            '\x1b' => skip_escape(&mut chars),
            '\u{009b}' => skip_csi(&mut chars),
            '\u{009d}' => skip_string(&mut chars, true),
            '\u{0090}' | '\u{0098}' | '\u{009e}' | '\u{009f}' => skip_string(&mut chars, false),
            '\u{061c}'
            | '\u{200e}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => {}
            ch if ch.is_control() => {}
            ch => output(row, ch),
        }
    }
}

fn skip_escape(chars: &mut Peekable<impl Iterator<Item = (usize, char)>>) {
    if !skip_embedded_controls(chars) {
        return;
    }
    match chars.peek().map(|(_, ch)| ch) {
        Some('[') => {
            chars.next();
            skip_csi(chars);
        }
        Some(']') => {
            chars.next();
            skip_string(chars, true);
        }
        Some('P' | 'X' | '^' | '_') => {
            chars.next();
            skip_string(chars, false);
        }
        _ => {
            if skip_ranges(chars, '\x20'..='\x2f') {
                chars.next_if(|(_, ch)| matches!(ch, '\x30'..='\x7e'));
            }
        }
    }
}

fn skip_csi(chars: &mut Peekable<impl Iterator<Item = (usize, char)>>) {
    if skip_ranges(chars, '\x30'..='\x3f') && skip_ranges(chars, '\x20'..='\x2f') {
        chars.next_if(|(_, ch)| matches!(ch, '\x40'..='\x7e'));
    }
}

fn skip_ranges(
    chars: &mut Peekable<impl Iterator<Item = (usize, char)>>,
    range: RangeInclusive<char>,
) -> bool {
    while skip_embedded_controls(chars) {
        if chars.next_if(|(_, ch)| range.contains(ch)).is_none() {
            return true;
        }
    }
    false
}

// A C0 inside a CSI/escape does not make the later parameters visible. CAN
// and SUB cancel it, and an ESC is left for the parser to treat as a new one.
fn skip_embedded_controls(chars: &mut Peekable<impl Iterator<Item = (usize, char)>>) -> bool {
    while let Some((_, ch)) = chars.next_if(|(_, ch)| (*ch < ' ' && *ch != '\x1b') || *ch == '\x7f')
    {
        if matches!(ch, '\x18' | '\x1a') {
            return false;
        }
    }
    true
}

fn skip_string(chars: &mut Peekable<impl Iterator<Item = (usize, char)>>, bell_ends: bool) {
    while let Some((_, ch)) = chars.next() {
        if matches!(ch, '\u{009c}' | '\x18' | '\x1a') || (bell_ends && ch == '\x07') {
            return;
        }
        if ch == '\x1b' && chars.next_if(|(_, next)| *next == '\\').is_some() {
            return;
        }
    }
}

#[cfg(test)]
mod tests;
