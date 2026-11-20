//! Private proof issued by the pane owner after Unix peer and run validation.
use super::owner::BindingRun;
use crate::runtime::agents;
use serde::Serialize;
use std::sync::Arc;
use uuid::Uuid;

const MAX_LABEL_BYTES: usize = 256;

pub(super) fn display_label(label: &str) -> String {
    if label.len() <= MAX_LABEL_BYTES {
        label.to_owned()
    } else {
        let end = label.floor_char_boundary(MAX_LABEL_BYTES - '…'.len_utf8());
        format!("{}…", &label[..end])
    }
}

#[derive(Clone, Serialize)]
pub(in crate::runtime) struct QuestionOrigin {
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub workspace_label: String,
    pub tab_label: String,
    pub pane_label: Option<String>,
}

pub(in crate::runtime) struct QuestionAuthor {
    issuer: Arc<agents::Context>,
    run: BindingRun,
    origin: QuestionOrigin,
}

impl QuestionAuthor {
    pub(super) fn new(
        issuer: Arc<agents::Context>,
        run: BindingRun,
        origin: QuestionOrigin,
    ) -> Self {
        Self {
            issuer,
            run,
            origin,
        }
    }

    pub(in crate::runtime) fn is_for(&self, issuer: &Arc<agents::Context>) -> bool {
        Arc::ptr_eq(&self.issuer, issuer)
    }

    pub(in crate::runtime) fn is_current(&self) -> bool {
        self.run.is_current()
    }

    pub(in crate::runtime) fn while_current<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        self.run.while_current(effect)
    }

    pub(in crate::runtime) fn lock_current(&self) -> Option<impl Drop + '_> {
        self.run.lock_current()
    }

    #[cfg(test)]
    pub(in crate::runtime) fn run_unlocked_for_test(&self) -> bool {
        self.run.send_gate.unlocked_for_test()
    }

    pub(in crate::runtime) fn origin(&self) -> &QuestionOrigin {
        &self.origin
    }

    pub(in crate::runtime) async fn ended(&self) {
        self.run.ended().await;
    }
}
