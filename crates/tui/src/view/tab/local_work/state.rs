use std::collections::VecDeque;

use serde_json::{Value, json};
use sodashitsu_workspace_files::Version;
use tokio::time::Instant;
use uuid::Uuid;

use super::super::local_workspace::editor::Editor;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::view::tab) struct Owner {
    pub auth: Uuid,
    pub connection_epoch: Uuid,
    pub connection_id: Uuid,
    pub workspace: Uuid,
    pub tab: Uuid,
    pub pane: Uuid,
    pub run: Uuid,
    pub project_generation: u64,
}

impl Owner {
    pub fn body(&self, action: &str) -> Value {
        json!({"workspace_id": self.workspace, "pane_id": self.pane, "run_id": self.run,
            "connection_id": self.connection_id, "action": action})
    }
}

pub(super) struct Draft {
    pub owner: Owner,
    pub screen: Uuid,
    pub generation: Uuid,
    pub context: Uuid,
    pub target: Uuid,
    pub binding_revision: Uuid,
    pub name: String,
    pub expected: Option<String>,
    pub original: String,
    pub editor: Editor,
    pub revision: u64,
    pub authority: bool,
    pub attempted: bool,
    pub expires: Instant,
}

impl Draft {
    pub fn new(
        owner: Owner,
        screen: Uuid,
        context: Uuid,
        target: Uuid,
        binding_revision: Uuid,
        name: String,
        text: String,
        expected: Option<String>,
        expires: Instant,
    ) -> Option<Self> {
        let editor = Editor::with_limit(text.clone(), 256 * 1024)?;
        Some(Self {
            owner,
            screen,
            generation: Uuid::new_v4(),
            context,
            target,
            binding_revision,
            name,
            expected,
            original: text,
            editor,
            revision: 0,
            authority: true,
            attempted: false,
            expires,
        })
    }

    pub fn dirty(&self) -> bool {
        self.editor.text() != self.original
    }
    pub fn can_save(&self) -> bool {
        self.authority
            && !self.attempted
            && Instant::now() < self.expires
            && (self.dirty() || self.expected.is_none())
    }
    pub fn changed(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }
}

#[derive(Clone)]
pub(super) struct Meta {
    pub owner: Owner,
    pub screen: Uuid,
    pub context: Uuid,
    pub target: Option<Uuid>,
    pub binding_revision: Option<Uuid>,
    pub name: Option<String>,
    pub expected: Option<String>,
    pub submitted_sha256: Option<String>,
    pub draft_generation: Option<Uuid>,
    pub edit_revision: u64,
    pub action: String,
}

#[derive(Clone, Debug)]
pub(super) enum Outcome {
    BeforeSend,
    Rejected(String),
    Unknown,
    Committed { version: Option<String> },
}

pub(super) struct Record {
    pub meta: Meta,
    pub outcome: Outcome,
}

pub(super) struct Persistent {
    pub auth: Uuid,
    pub draft: Option<Draft>,
    pub records: VecDeque<Record>,
    pub active_screen: Option<Uuid>,
}

impl Default for Persistent {
    fn default() -> Self {
        Self {
            auth: Uuid::new_v4(),
            draft: None,
            records: VecDeque::new(),
            active_screen: None,
        }
    }
}

impl Persistent {
    pub fn retire(&mut self, owner: Option<&Owner>) {
        if let Some(draft) = &mut self.draft {
            if owner != Some(&draft.owner) {
                draft.authority = false;
                self.active_screen = None;
            }
        } else if owner.is_none() {
            self.active_screen = None;
        }
    }

    pub fn room(&self) -> bool {
        self.records.len() < 4
    }

    pub fn record(
        &mut self,
        meta: Meta,
        outcome: Outcome,
        checked: bool,
        current: Option<&Owner>,
    ) -> bool {
        if !self.room() {
            return false;
        }
        let mut adopted = false;
        if let (
            Outcome::Committed {
                version: Some(version),
            },
            Some(draft),
        ) = (&outcome, &mut self.draft)
        {
            if checked
                && meta.action == "write"
                && current == Some(&meta.owner)
                && draft.owner == meta.owner
                && self.active_screen == Some(meta.screen)
                && draft.screen == meta.screen
                && Some(draft.generation) == meta.draft_generation
                && draft.revision == meta.edit_revision
                && draft.context == meta.context
                && Some(draft.target) == meta.target
                && Some(draft.binding_revision) == meta.binding_revision
                && Some(&draft.name) == meta.name.as_ref()
                && draft.expected == meta.expected
                && draft.authority
                && Instant::now() < draft.expires
                && meta.submitted_sha256.as_deref()
                    == Some(Version::of(draft.editor.text().as_bytes()).as_str())
            {
                draft.original = draft.editor.text().to_owned();
                draft.expected = Some(version.clone());
                draft.attempted = false;
                adopted = true;
            }
        }
        self.records.push_back(Record { meta, outcome });
        adopted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn fixture() -> (Persistent, Owner, Meta) {
        let id = Uuid::new_v4;
        let owner = Owner {
            auth: id(),
            connection_epoch: id(),
            connection_id: id(),
            workspace: id(),
            tab: id(),
            pane: id(),
            run: id(),
            project_generation: 1,
        };
        let screen = id();
        let mut draft = Draft::new(
            owner.clone(),
            screen,
            id(),
            id(),
            id(),
            "note".into(),
            "old".into(),
            Some("old-version".into()),
            Instant::now() + Duration::from_secs(60),
        )
        .unwrap();
        draft.editor.insert("new");
        draft.changed();
        draft.attempted = true;
        let meta = Meta {
            owner: owner.clone(),
            screen,
            context: draft.context,
            target: Some(draft.target),
            binding_revision: Some(draft.binding_revision),
            name: Some(draft.name.clone()),
            expected: draft.expected.clone(),
            submitted_sha256: Some(
                Version::of(draft.editor.text().as_bytes())
                    .as_str()
                    .to_owned(),
            ),
            draft_generation: Some(draft.generation),
            edit_revision: draft.revision,
            action: "write".into(),
        };
        (
            Persistent {
                auth: owner.auth,
                draft: Some(draft),
                records: VecDeque::new(),
                active_screen: Some(screen),
            },
            owner,
            meta,
        )
    }
    fn committed() -> Outcome {
        Outcome::Committed {
            version: Some("saved".into()),
        }
    }

    #[test]
    fn adopts_only_exact_commit() {
        let (mut p, owner, meta) = fixture();
        assert!(p.record(meta, committed(), true, Some(&owner)));
        let d = p.draft.unwrap();
        assert!(!d.dirty());
        assert_eq!(d.expected.as_deref(), Some("saved"));
        assert!(!d.attempted);
    }

    #[test]
    fn altered_identity_or_content_never_adopts() {
        for case in 0..12 {
            let (mut p, owner, mut meta) = fixture();
            match case {
                0 => meta.owner.connection_epoch = Uuid::new_v4(),
                1 => meta.screen = Uuid::new_v4(),
                2 => meta.edit_revision += 1,
                3 => meta.context = Uuid::new_v4(),
                4 => meta.submitted_sha256 = Some("wrong".into()),
                5 => meta.target = Some(Uuid::new_v4()),
                6 => meta.binding_revision = Some(Uuid::new_v4()),
                7 => meta.name = Some("other".into()),
                8 => meta.expected = None,
                9 => meta.draft_generation = Some(Uuid::new_v4()),
                10 => p.active_screen = Some(Uuid::new_v4()),
                _ => p.draft.as_mut().unwrap().expires = Instant::now(),
            }
            assert!(
                !p.record(meta, committed(), true, Some(&owner)),
                "case {case}"
            );
            assert!(p.draft.unwrap().dirty());
        }
    }

    #[test]
    fn retired_authority_does_not_return_and_unknown_does_not_adopt() {
        let (mut p, owner, meta) = fixture();
        p.retire(None);
        p.retire(Some(&owner));
        assert!(!p.draft.as_ref().unwrap().authority);
        p.active_screen = Some(meta.screen);
        assert!(!p.record(meta.clone(), committed(), true, Some(&owner)));
        let (mut p, owner, meta) = fixture();
        assert!(!p.record(meta, Outcome::Unknown, true, Some(&owner)));
        assert!(p.draft.unwrap().dirty());
    }

    #[test]
    fn records_are_bounded_and_contain_only_metadata() {
        let (mut p, owner, meta) = fixture();
        for _ in 0..4 {
            assert!(!p.record(meta.clone(), Outcome::Unknown, false, Some(&owner)));
        }
        assert!(!p.room());
        assert!(!p.record(meta, committed(), true, Some(&owner)));
        assert_eq!(p.records.len(), 4);
        assert!(p.draft.unwrap().dirty());
    }
}
