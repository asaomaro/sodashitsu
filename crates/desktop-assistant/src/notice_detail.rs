//! State for one explicitly selected notification. No operation here writes to a PTY.
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Key {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub notice_id: Uuid,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Attempt {
    pub key: Key,
    pub agent_id: Uuid,
    pub attempt_id: Uuid,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Receipt {
    Pending,
    Written,
    Unwritten,
    Partial(usize),
    Unknown,
    AlreadyAttempted,
}

/// Editing and generated content have separate lifetimes. A receipt stays pinned
/// to its original key even when the notice, connection, or source expires.
#[derive(Debug)]
pub struct Detail {
    pub key: Key,
    pub text: String,
    pub generated: Option<String>,
    pub agent_id: Option<Uuid>,
    pub attempt: Option<Attempt>,
    pub receipt: Option<Receipt>,
    pub generation: u64,
}

impl Detail {
    pub fn new(key: Key) -> Self {
        Self {
            key,
            text: String::new(),
            generated: None,
            agent_id: None,
            attempt: None,
            receipt: None,
            generation: 0,
        }
    }

    /// Called immediately on source, settings, notice or connection invalidation.
    pub fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.generated = None;
        self.agent_id = None;
    }

    /// Ignore responses started before an invalidation or refresh.
    pub fn set_generated(
        &mut self,
        generation: u64,
        agent_id: Uuid,
        draft: Option<String>,
    ) -> bool {
        if self.generation != generation || agent_id.is_nil() {
            return false;
        }
        self.agent_id = Some(agent_id);
        self.generated = draft;
        true
    }

    /// A nonempty editor can only be replaced after explicit confirmation.
    pub fn use_generated(&mut self, replace_confirmed: bool) -> bool {
        let Some(generated) = &self.generated else {
            return false;
        };
        if !self.text.is_empty() && !replace_confirmed {
            return false;
        }
        self.text.clone_from(generated);
        true
    }

    /// The caller creates a UUID only as part of an explicit send click.
    /// Any attempted write permanently blocks another send for this detail.
    pub fn begin_send(&mut self, attempt_id: Uuid) -> Option<(Attempt, String)> {
        if self.attempt.is_some() || attempt_id.is_nil() || self.text.trim().is_empty() {
            return None;
        }
        let attempt = Attempt {
            key: self.key,
            agent_id: self.agent_id?,
            attempt_id,
        };
        self.attempt = Some(attempt);
        self.receipt = Some(Receipt::Pending);
        Some((attempt, self.text.clone()))
    }

    pub fn apply_receipt(&mut self, attempt: Attempt, receipt: Receipt) -> bool {
        if self.attempt != Some(attempt) {
            return false;
        }
        // A final observation cannot be replaced by a late response. Unknown
        // remains recoverable by a status lookup for this exact attempt.
        if matches!(
            self.receipt,
            Some(
                Receipt::Written
                    | Receipt::Unwritten
                    | Receipt::Partial(_)
                    | Receipt::AlreadyAttempted
            )
        ) && self.receipt != Some(receipt)
        {
            return false;
        }
        self.receipt = Some(receipt);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }
    fn detail() -> Detail {
        Detail::new(Key {
            workspace_id: id(1),
            pane_id: id(2),
            run_id: id(3),
            notice_id: id(4),
        })
    }
    #[test]
    fn invalidate_preserves_editor_and_ignores_late_generation() {
        let mut d = detail();
        assert!(d.set_generated(0, id(5), Some("draft".into())));
        assert!(d.use_generated(false));
        d.text.push_str(" edited");
        d.invalidate();
        assert!(!d.set_generated(0, id(5), Some("late".into())));
        assert_eq!(d.text, "draft edited");
        assert!(d.begin_send(id(6)).is_none());
    }
    #[test]
    fn verified_recipient_without_generated_draft_can_receive_manual_reply_once() {
        let mut d = detail();
        d.text = "manual reply".into();
        assert!(d.begin_send(id(6)).is_none());
        assert!(d.set_generated(0, id(5), None));
        assert!(d.generated.is_none());
        let (attempt, text) = d.begin_send(id(6)).unwrap();
        assert_eq!(attempt.agent_id, id(5));
        assert_eq!(text, "manual reply");
        assert!(d.apply_receipt(attempt, Receipt::Unknown));
        d.invalidate();
        assert!(!d.set_generated(0, id(5), None));
        assert!(d.set_generated(d.generation, id(5), None));
        assert!(d.begin_send(id(7)).is_none());
    }

    #[test]
    fn replacing_and_resending_require_explicit_actions() {
        let mut d = detail();
        d.text = "mine".into();
        d.set_generated(0, id(5), Some("draft".into()));
        assert!(!d.use_generated(false));
        assert_eq!(d.text, "mine");
        assert!(d.use_generated(true));
        let (a, _) = d.begin_send(id(6)).unwrap();
        d.invalidate();
        assert!(d.apply_receipt(a, Receipt::Partial(3)));
        assert!(!d.apply_receipt(a, Receipt::Pending));
        assert!(d.begin_send(id(7)).is_none());
        assert_eq!(d.receipt, Some(Receipt::Partial(3)));
    }
}
