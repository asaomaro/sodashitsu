//! Render and bind the local machine inbox to the identity actually painted.
use crate::{
    connection::tab::{DecisionDisplay, InboxStatus, TabConnection},
    input::Scroll,
    screen::{CursorMode, Size, clear_and_heading, position},
};
use sodashitsu_protocol::notifications::{Kind, Status, live::LiveNotice};
use unicode_width::UnicodeWidthChar;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    pub notice: LiveNotice,
    pub tab_id: Uuid,
}
pub(super) struct InboxView {
    selected: Option<Shown>,
    initialized: bool,
    drawn: Option<Shown>,
    offset: usize,
    visible: usize,
}
impl InboxView {
    pub(super) fn new() -> Self {
        Self {
            selected: None,
            initialized: false,
            drawn: None,
            offset: 0,
            visible: 0,
        }
    }
    pub(super) fn invalidate(&mut self) {
        self.drawn = None;
    }
    fn rows(connection: &TabConnection) -> Vec<Shown> {
        connection
            .inbox_rows()
            .into_iter()
            .filter_map(|notice| {
                let label = connection.waiting_label(notice.target.pane_id)?;
                (label.workspace_id == notice.target.workspace_id).then_some(Shown {
                    notice,
                    tab_id: label.tab_id,
                })
            })
            .collect()
    }
    fn reconcile(&mut self, rows: &[Shown]) {
        if self
            .selected
            .is_some_and(|selected| !rows.contains(&selected))
        {
            self.selected = None;
            self.drawn = None;
        }
    }
    pub(super) fn chosen(&self, connection: &TabConnection) -> Option<Shown> {
        let selected = self.drawn?;
        (connection.inbox_status() == InboxStatus::Ready
            && Self::rows(connection).contains(&selected)
            && connection
                .waiting_label(selected.notice.target.pane_id)
                .is_some_and(|label| label.visible))
        .then_some(selected)
    }
    pub(super) fn choose(&mut self, connection: &TabConnection, movement: Scroll) {
        let rows = Self::rows(connection);
        if rows.is_empty() {
            self.selected = None;
            self.drawn = None;
            return;
        }
        let previous = self
            .selected
            .and_then(|selected| rows.iter().position(|row| *row == selected));
        let last = rows.len() - 1;
        let page = self.visible.saturating_sub(1).max(1);
        let index = match movement {
            Scroll::Up => previous.and_then(|i| i.checked_sub(1)).unwrap_or(last),
            Scroll::Down => previous.map_or(0, |i| (i + 1) % rows.len()),
            Scroll::PageUp => previous.unwrap_or(last).saturating_sub(page),
            Scroll::PageDown => previous.map_or(0, |i| (i + page).min(last)),
        };
        self.selected = Some(rows[index]);
        self.drawn = None;
    }
    pub(super) fn frame(
        &mut self,
        size: Size,
        connection: &TabConnection,
        cursor: CursorMode,
    ) -> String {
        let rows = Self::rows(connection);
        let complete = connection.inbox_status() == InboxStatus::Ready
            && rows.len() == connection.inbox_rows().len();
        if complete && !self.initialized {
            self.selected = rows.first().copied();
            self.initialized = true;
        }
        self.reconcile(&rows);
        let status = match connection.inbox_status() {
            InboxStatus::Syncing => "Syncing notifications".to_owned(),
            InboxStatus::Incomplete | InboxStatus::Closed => "Notifications unavailable".to_owned(),
            InboxStatus::Ready if !complete => "Notifications incomplete".to_owned(),
            InboxStatus::Ready => format!("Notifications ({})", rows.len()),
        };
        let mut output = clear_and_heading(size, &status, cursor);
        let details = self.selected.and_then(|selected| {
            identity_details(selected, &connection.waiting_identities(), size)
        });
        let safe = complete
            && size.columns >= 24
            && size.rows >= 6
            && (self.selected.is_none() || details.is_some());
        self.visible = size.rows.saturating_sub(5);
        self.offset = self.offset.min(rows.len().saturating_sub(self.visible));
        if let Some(index) = self
            .selected
            .and_then(|s| rows.iter().position(|row| *row == s))
        {
            if index < self.offset {
                self.offset = index;
            }
            if index >= self.offset + self.visible {
                self.offset = (index + 1).saturating_sub(self.visible);
            }
        }
        self.drawn = None;
        for (line, row) in rows.iter().skip(self.offset).take(self.visible).enumerate() {
            let label = connection
                .waiting_label(row.notice.target.pane_id)
                .expect("rows have labels");
            let mark = if Some(*row) == self.selected {
                ">"
            } else {
                " "
            };
            let kind = if row.notice.notice.kind == Kind::Completed {
                "C"
            } else {
                "W"
            };
            let deferred = if connection.waiting_status(row.notice) == Some(Status::Deferred) {
                "D"
            } else {
                " "
            };
            let elapsed = elapsed(row.notice.notice.occurred_at);
            let pane = row.notice.target.pane_id.simple().to_string();
            let workspace = row.notice.target.workspace_id.simple().to_string();
            let text = if size.columns < 50 {
                format!("{mark} {kind}{deferred} {elapsed} {}", &pane[..8])
            } else {
                format!(
                    "{mark} {kind}{deferred} {elapsed} {} {} {} {}",
                    &workspace[..8],
                    clean(&label.workspace),
                    clean(&label.tab),
                    clean(label.pane.as_deref().unwrap_or(&pane[..8]))
                )
            };
            position(&mut output, 0, line + 1);
            clip(&mut output, &text, size.columns);
        }
        if size.rows >= 6 {
            if let Some(details) = &details {
                for (index, line) in details.iter().enumerate() {
                    position(&mut output, 0, size.rows - 4 + index);
                    clip(&mut output, line, size.columns);
                }
                if safe
                    && self.selected.is_some_and(|selected| {
                        rows.iter()
                            .skip(self.offset)
                            .take(self.visible)
                            .any(|row| *row == selected)
                    })
                {
                    self.drawn = self.selected;
                }
            }
        }
        if size.rows >= 1 {
            position(&mut output, 0, size.rows - 1);
            let help = if !complete {
                "Syncing; Esc closes"
            } else if !safe {
                "Widen or resize; Esc closes"
            } else {
                match connection.decision_display() {
                    DecisionDisplay::Syncing => "Syncing decisions; Esc closes",
                    DecisionDisplay::Saving => "Saving; Esc closes",
                    DecisionDisplay::Unconfirmed | DecisionDisplay::Blocked => {
                        "Outcome unknown; Esc closes"
                    }
                    DecisionDisplay::Failed => "Decision unavailable; Esc closes",
                    DecisionDisplay::Ready => "d defer r/Delete resolve Enter open Esc close",
                }
            };
            clip(&mut output, help, size.columns);
        }
        output
    }
}
fn identity_details(
    selected: Shown,
    identities: &[(Uuid, Uuid, Uuid)],
    size: Size,
) -> Option<[String; 3]> {
    if size.columns < 24 || size.rows < 6 {
        return None;
    }
    let target = selected.notice.target;
    let ids = [target.workspace_id, selected.tab_id, target.pane_id];
    let mut details = [String::new(), String::new(), String::new()];
    for (index, (id, tag)) in ids.into_iter().zip(["w", "t", "p"]).enumerate() {
        let encoded = id.simple().to_string();
        let length = (8..=32).find(|length| {
            identities
                .iter()
                .map(|item| match index {
                    0 => item.0,
                    1 => item.1,
                    _ => item.2,
                })
                .filter(|other| *other != id)
                .all(|other| !other.simple().to_string().starts_with(&encoded[..*length]))
        })?;
        let line = format!("{tag} {}", &encoded[..length]);
        if line.len() > size.columns {
            return None;
        }
        details[index] = line;
    }
    Some(details)
}
fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control() && !matches!(*c, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect()
}
fn clip(output: &mut String, text: &str, mut remaining: usize) {
    for c in clean(text).chars() {
        let Some(width) = c.width() else { continue };
        if width > remaining {
            break;
        }
        remaining -= width;
        output.push(c);
    }
}
fn elapsed(at: Option<u64>) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok());
    match (now, at) {
        (Some(now), Some(at)) if now >= at => format!("{}s", (now - at) / 1000),
        _ => "?".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strips_terminal_controls_and_bidi_but_keeps_unicode() {
        assert_eq!(
            clean("a\u{1b}[31m\n字\u{202e}z\u{2066}x\u{2028}y\u{2029}q"),
            "a[31m字zxyq"
        );
    }
    #[test]
    fn missing_and_future_occurrence_are_unknown() {
        assert_eq!(elapsed(None), "?");
        assert_eq!(elapsed(Some(u64::MAX)), "?");
    }
    #[test]
    fn moved_or_replaced_row_clears_selection_without_auto_selecting_another() {
        use sodashitsu_protocol::notifications::{Notice, Target};
        let notice = LiveNotice {
            target: Target {
                workspace_id: Uuid::from_u128(1),
                pane_id: Uuid::from_u128(2),
                run_id: Uuid::from_u128(3),
            },
            notice: Notice {
                notice_id: Uuid::from_u128(4),
                kind: Kind::Waiting,
                occurred_at: None,
            },
        };
        let shown = Shown {
            notice,
            tab_id: Uuid::from_u128(5),
        };
        let mut view = InboxView::new();
        view.initialized = true;
        view.selected = Some(shown);
        view.drawn = Some(shown);
        let moved = Shown {
            tab_id: Uuid::from_u128(6),
            ..shown
        };
        view.reconcile(&[moved]);
        assert_eq!(view.selected, None);
        assert_eq!(view.drawn, None);
        view.reconcile(&[moved]);
        assert_eq!(view.selected, None);
    }
    fn sample(workspace: Uuid, tab: Uuid, pane: Uuid) -> Shown {
        use sodashitsu_protocol::notifications::{Notice, Target};
        Shown {
            notice: LiveNotice {
                target: Target {
                    workspace_id: workspace,
                    pane_id: pane,
                    run_id: Uuid::from_u128(9),
                },
                notice: Notice {
                    notice_id: Uuid::from_u128(10),
                    kind: Kind::Waiting,
                    occurred_at: None,
                },
            },
            tab_id: tab,
        }
    }
    #[test]
    fn details_extend_collisions_ignore_duplicates_and_obey_width() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let chosen = sample(a, a, a);
        let same = [(a, a, a), (a, a, a)];
        let size = Size {
            columns: 24,
            rows: 6,
        };
        assert_eq!(
            identity_details(chosen, &same, size).unwrap(),
            ["w 00000000", "t 00000000", "p 00000000"]
        );
        let colliding = [(a, a, a), (b, b, b)];
        assert!(identity_details(chosen, &colliding, size).is_none());
        let wide = Size {
            columns: 34,
            rows: 6,
        };
        let detail = identity_details(chosen, &colliding, wide).unwrap();
        assert_eq!(detail[0], format!("w {}", a.simple()));
        assert_eq!(detail[1], format!("t {}", a.simple()));
        assert_eq!(detail[2], format!("p {}", a.simple()));
        assert_eq!(
            identity_details(
                chosen,
                &colliding.into_iter().rev().collect::<Vec<_>>(),
                wide
            )
            .unwrap(),
            detail
        );
        assert!(
            identity_details(
                chosen,
                &same,
                Size {
                    columns: 23,
                    rows: 6
                }
            )
            .is_none()
        );
        assert!(
            identity_details(
                chosen,
                &same,
                Size {
                    columns: 24,
                    rows: 5
                }
            )
            .is_none()
        );
    }
    #[test]
    fn identity_reconciliation_retains_selection_across_reordering() {
        let a = sample(Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let b = sample(Uuid::from_u128(4), Uuid::from_u128(5), Uuid::from_u128(6));
        let mut view = InboxView::new();
        view.initialized = true;
        view.selected = Some(a);
        view.reconcile(&[b, a]);
        assert_eq!(view.selected, Some(a));
        view.reconcile(&[a, b]);
        assert_eq!(view.selected, Some(a));
    }
}
