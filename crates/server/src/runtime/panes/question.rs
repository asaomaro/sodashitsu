//! Private proof issued by the pane owner after Unix peer and run validation.
use super::owner::BindingRun;
use crate::runtime::agents;
use serde::Serialize;
use std::sync::Arc;
use uuid::Uuid;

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

    pub(in crate::runtime) fn origin(&self) -> &QuestionOrigin {
        &self.origin
    }

    pub(in crate::runtime) async fn ended(&self) {
        self.run.ended().await;
    }
}
