//! Outer-terminal desktop notification delivery (OSC 9, OSC 99, OSC 777, BEL, and tmux passthrough).
use sodashitsu_protocol::notifications::{Kind, live::LiveNotice};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Debounce delay before firing blocked/waiting notifications (TS `BLOCKED_DELAY_MS = 1000`).
pub(crate) const BLOCKED_DELAY_MS: u64 = 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ObservedNotice {
    pub(crate) kind: Kind,
    pub(crate) pane_id: Uuid,
    pub(crate) label: String,
    pub(crate) sequence: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Delivery {
    Osc9,
    Osc99,
    Osc777,
    Bell,
    None,
}

impl Delivery {
    pub(crate) fn from_env() -> Self {
        let pref = std::env::var("SODA_TUI_NOTIFY_DELIVERY").ok();
        Self::resolve(pref.as_deref(), |key| std::env::var(key).ok())
    }

    pub(crate) fn resolve(pref: Option<&str>, env: impl Fn(&str) -> Option<String>) -> Self {
        match pref.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("osc9") => return Self::Osc9,
            Some("osc99") => return Self::Osc99,
            Some("osc777") => return Self::Osc777,
            Some("bell") => return Self::Bell,
            Some("off" | "none") => return Self::None,
            _ => {}
        }
        Self::detect(env)
    }

    pub(crate) fn detect(env: impl Fn(&str) -> Option<String>) -> Self {
        if let Some(program) = env("TERM_PROGRAM") {
            match program.as_str() {
                "ghostty" | "iTerm.app" | "WezTerm" => return Self::Osc9,
                _ => {}
            }
        }
        if env("KITTY_WINDOW_ID").is_some_and(|v| !v.is_empty()) {
            return Self::Osc99;
        }
        if env("GHOSTTY_RESOURCES_DIR").is_some_and(|v| !v.is_empty()) {
            return Self::Osc9;
        }
        if let Some(term) = env("TERM") {
            if term == "xterm-ghostty" {
                return Self::Osc9;
            }
            if term == "xterm-kitty" {
                return Self::Osc99;
            }
            if term.contains("wezterm") {
                return Self::Osc9;
            }
        }
        if env("WT_SESSION").is_some_and(|v| !v.is_empty()) {
            return Self::Osc777;
        }
        Self::None
    }
}

/// Remove C0, DEL, and C1 control characters while collapsing newlines/tabs to spaces.
pub(crate) fn sanitize_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\n' | '\r' | '\t' => out.push(' '),
            c if is_control(c as u32) => {}
            c => out.push(c),
        }
    }
    out
}

fn is_control(cp: u32) -> bool {
    cp <= 0x1f || (0x7f..=0x9f).contains(&cp)
}

/// Wrap an escape sequence in tmux DCS passthrough with doubled inner ESC bytes.
pub(crate) fn wrap_tmux(seq: &str) -> String {
    let mut out = String::with_capacity(seq.len() + 16);
    out.push_str("\x1bPtmux;");
    for ch in seq.chars() {
        if ch == '\x1b' {
            out.push('\x1b');
        }
        out.push(ch);
    }
    out.push_str("\x1b\\");
    out
}

pub(crate) fn notification_sequence(
    delivery: Delivery,
    title: &str,
    body: &str,
    tmux: bool,
) -> String {
    let t = sanitize_text(title);
    let b = sanitize_text(body);
    let seq = match delivery {
        Delivery::Osc9 => {
            if b.is_empty() {
                format!("\x1b]9;{t}\x1b\\")
            } else {
                format!("\x1b]9;{t}: {b}\x1b\\")
            }
        }
        Delivery::Osc99 => {
            if b.is_empty() {
                format!("\x1b]99;;{t}\x1b\\")
            } else {
                format!("\x1b]99;i=1:d=0;{t}\x1b\\\x1b]99;i=1:p=body;{b}\x1b\\")
            }
        }
        Delivery::Osc777 => {
            let t7 = t.replace(';', "，");
            let b7 = b.replace(';', "，");
            format!("\x1b]777;notify;{t7};{b7}\x1b\\")
        }
        Delivery::Bell => return "\x07".to_owned(),
        Delivery::None => return String::new(),
    };
    if tmux { wrap_tmux(&seq) } else { seq }
}

pub(crate) struct Tracker {
    delivery: Delivery,
    tmux: bool,
    baseline: bool,
    seen: HashSet<Uuid>,
    pending_blocked: HashMap<Uuid, Instant>,
}

impl Tracker {
    pub(crate) fn from_env() -> Self {
        let tmux = std::env::var_os("TMUX").is_some_and(|v| !v.is_empty());
        Self::new(Delivery::from_env(), tmux)
    }

    pub(crate) fn new(delivery: Delivery, tmux: bool) -> Self {
        Self {
            delivery,
            tmux,
            baseline: false,
            seen: HashSet::new(),
            pending_blocked: HashMap::new(),
        }
    }

    pub(crate) fn reset(&mut self) {
        self.baseline = false;
        self.seen.clear();
        self.pending_blocked.clear();
    }

    /// Observe notifications with 1s blocked debounce and decoupled toast/BEL events
    /// (fires events even when `self.delivery == Delivery::None`).
    pub(crate) fn observe_events(
        &mut self,
        rows: &[LiveNotice],
        is_unviewed: impl Fn(&LiveNotice) -> bool,
        active_pane: Option<Uuid>,
        label_of: impl Fn(Uuid) -> String,
        now: Instant,
    ) -> Vec<ObservedNotice> {
        self.seen
            .retain(|id| rows.iter().any(|row| row.notice.notice_id == *id));
        self.pending_blocked
            .retain(|id, _| rows.iter().any(|row| row.notice.notice_id == *id));
        if !self.baseline {
            for row in rows {
                self.seen.insert(row.notice.notice_id);
            }
            self.baseline = true;
            return Vec::new();
        }
        let delay = Duration::from_millis(BLOCKED_DELAY_MS);
        let mut out = Vec::new();
        for row in rows {
            let id = row.notice.notice_id;
            if self.seen.contains(&id) {
                continue;
            }
            if !is_unviewed(row) || Some(row.target.pane_id) == active_pane {
                self.seen.insert(id);
                self.pending_blocked.remove(&id);
                continue;
            }
            if row.notice.kind == Kind::Waiting {
                let first_seen = *self.pending_blocked.entry(id).or_insert(now);
                if now.saturating_duration_since(first_seen) < delay {
                    continue;
                }
                self.pending_blocked.remove(&id);
            }
            self.seen.insert(id);
            let title = match row.notice.kind {
                Kind::Waiting => "入力待ち",
                Kind::Completed => "完了",
            };
            let raw_label = label_of(row.target.pane_id);
            let body = if raw_label.trim().is_empty() {
                row.target.pane_id.to_string()[..8].to_owned()
            } else {
                raw_label
            };
            let seq = if self.delivery == Delivery::None {
                None
            } else {
                let s = notification_sequence(self.delivery, title, &body, self.tmux);
                (!s.is_empty()).then_some(s)
            };
            out.push(ObservedNotice {
                kind: row.notice.kind,
                pane_id: row.target.pane_id,
                label: body,
                sequence: seq,
            });
        }
        out
    }

    pub(crate) fn next_debounce_deadline(&self) -> Option<Instant> {
        let delay = Duration::from_millis(BLOCKED_DELAY_MS);
        self.pending_blocked.values().map(|t| *t + delay).min()
    }

    pub(crate) fn observe(
        &mut self,
        rows: &[LiveNotice],
        is_unviewed: impl Fn(&LiveNotice) -> bool,
        active_pane: Option<Uuid>,
        label_of: impl Fn(Uuid) -> String,
    ) -> Vec<String> {
        self.seen
            .retain(|id| rows.iter().any(|row| row.notice.notice_id == *id));
        if !self.baseline {
            for row in rows {
                self.seen.insert(row.notice.notice_id);
            }
            self.baseline = true;
            return Vec::new();
        }
        let mut out = Vec::new();
        for row in rows {
            if !self.seen.insert(row.notice.notice_id) {
                continue;
            }
            if self.delivery == Delivery::None
                || !is_unviewed(row)
                || Some(row.target.pane_id) == active_pane
            {
                continue;
            }
            let title = match row.notice.kind {
                Kind::Waiting => "入力待ち",
                Kind::Completed => "完了",
            };
            let raw_label = label_of(row.target.pane_id);
            let body = if raw_label.trim().is_empty() {
                row.target.pane_id.to_string()[..8].to_owned()
            } else {
                raw_label
            };
            let seq = notification_sequence(self.delivery, title, &body, self.tmux);
            if !seq.is_empty() {
                out.push(seq);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::notifications::{Notice, Target};

    fn live(pane: u128, notice: u128, kind: Kind) -> LiveNotice {
        LiveNotice {
            target: Target {
                workspace_id: Uuid::from_u128(1),
                pane_id: Uuid::from_u128(pane),
                run_id: Uuid::from_u128(10),
            },
            notice: Notice {
                notice_id: Uuid::from_u128(notice),
                kind,
                occurred_at: Some(100),
            },
        }
    }

    #[test]
    fn detect_and_override_delivery_modes() {
        let env_of = |pairs: &[(&str, &str)]| {
            let map: Vec<(String, String)> = pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            move |key: &str| map.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
        };
        assert_eq!(
            Delivery::resolve(None, env_of(&[("TERM_PROGRAM", "WezTerm")])),
            Delivery::Osc9
        );
        assert_eq!(
            Delivery::resolve(None, env_of(&[("TERM_PROGRAM", "ghostty")])),
            Delivery::Osc9
        );
        assert_eq!(
            Delivery::resolve(None, env_of(&[("KITTY_WINDOW_ID", "1")])),
            Delivery::Osc99
        );
        assert_eq!(
            Delivery::resolve(None, env_of(&[("TERM", "xterm-kitty")])),
            Delivery::Osc99
        );
        assert_eq!(
            Delivery::resolve(None, env_of(&[("WT_SESSION", "abc")])),
            Delivery::Osc777
        );
        assert_eq!(
            Delivery::resolve(None, env_of(&[("TERM", "xterm-256color")])),
            Delivery::None
        );
        assert_eq!(
            Delivery::resolve(Some("bell"), env_of(&[("TERM_PROGRAM", "WezTerm")])),
            Delivery::Bell
        );
        assert_eq!(
            Delivery::resolve(Some("off"), env_of(&[("KITTY_WINDOW_ID", "1")])),
            Delivery::None
        );
        assert_eq!(
            Delivery::resolve(Some("osc777"), env_of(&[])),
            Delivery::Osc777
        );
    }

    #[test]
    fn sanitize_and_sequences_including_tmux_passthrough() {
        assert_eq!(
            sanitize_text("a\nb\tc\r\x1b]9;evil\x07\x7f\u{009b}31m\u{009c}ok"),
            "a b c ]9;evil31mok"
        );
        assert_eq!(
            notification_sequence(Delivery::Osc9, "完了", "pane-1", false),
            "\x1b]9;完了: pane-1\x1b\\"
        );
        assert_eq!(
            notification_sequence(Delivery::Osc99, "完了", "pane-1", false),
            "\x1b]99;i=1:d=0;完了\x1b\\\x1b]99;i=1:p=body;pane-1\x1b\\"
        );
        assert_eq!(
            notification_sequence(Delivery::Osc777, "完了;1", "a;b", false),
            "\x1b]777;notify;完了，1;a，b\x1b\\"
        );
        assert_eq!(
            notification_sequence(Delivery::Bell, "完了", "pane-1", true),
            "\x07"
        );
        assert_eq!(
            notification_sequence(Delivery::None, "完了", "pane-1", true),
            ""
        );
        assert_eq!(
            notification_sequence(Delivery::Osc9, "完了", "pane-1", true),
            "\x1bPtmux;\x1b\x1b]9;完了: pane-1\x1b\x1b\\\x1b\\"
        );
    }

    #[test]
    fn tracker_baselines_suppresses_active_and_deferred_and_resets() {
        let mut tracker = Tracker::new(Delivery::Osc9, false);
        let n1 = live(2, 100, Kind::Completed);
        let n2 = live(3, 101, Kind::Completed);
        let n3 = live(4, 102, Kind::Waiting);

        // Initial baseline swallows pre-existing notice n1
        assert!(
            tracker
                .observe(&[n1], |_| true, Some(Uuid::from_u128(9)), |_| "p".into())
                .is_empty()
        );
        // Active pane n2 is suppressed; background unviewed n3 is emitted
        let emitted = tracker.observe(
            &[n1, n2, n3],
            |_| true,
            Some(Uuid::from_u128(3)),
            |_| "bg".into(),
        );
        assert_eq!(emitted, vec!["\x1b]9;入力待ち: bg\x1b\\"]);
        // Deferred notice is excluded even if new
        let n4 = live(5, 103, Kind::Completed);
        assert!(
            tracker
                .observe(
                    &[n1, n2, n3, n4],
                    |r| r.notice.notice_id != n4.notice.notice_id,
                    Some(Uuid::from_u128(9)),
                    |_| "def".into()
                )
                .is_empty()
        );
        // Reset re-arms baseline so re-observing existing notices does not re-emit
        tracker.reset();
        assert!(
            tracker
                .observe(&[n3], |_| true, Some(Uuid::from_u128(9)), |_| "bg".into())
                .is_empty()
        );
    }
}
