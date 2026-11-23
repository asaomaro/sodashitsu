//! Read the selected tab's terminal traversal from the current session.
use sodashitsu_domain::{Direction, Layout, SessionDocument};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabScope {
    pub(crate) workspace: Uuid,
    pub(crate) tab: Uuid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cycle {
    Next,
    Previous,
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabMove {
    Relative(Cycle),
    Number(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabEdit {
    Zoom,
    Split(Direction),
}

#[cfg(target_os = "linux")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct WorkspaceChoice {
    pub(crate) id: Uuid,
    pub(crate) title: String,
}

#[cfg(target_os = "linux")]
pub(crate) fn workspace_choices(document: &SessionDocument, current: Uuid) -> Vec<WorkspaceChoice> {
    use std::path::Path;

    let snapshot = document.snapshot();
    snapshot
        .groups
        .iter()
        .map(Some)
        .chain(std::iter::once(None))
        .flat_map(|group| {
            let id = group.map(|group| group.id);
            let collapsed = group.is_some_and(|group| group.collapsed);
            snapshot.workspaces.iter().filter(move |workspace| {
                workspace.group_id == id && (!collapsed || workspace.id == current)
            })
        })
        .take(9)
        .map(|workspace| {
            let title = if workspace.label.is_empty() {
                Path::new(&workspace.cwd)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map_or_else(
                        || workspace.id.simple().to_string()[..8].to_owned(),
                        str::to_owned,
                    )
            } else {
                workspace.label.clone()
            };
            WorkspaceChoice {
                id: workspace.id,
                title,
            }
        })
        .collect()
}

#[derive(Clone, Copy)]
pub(crate) struct Neighbor {
    pub(crate) from: Uuid,
    pub(crate) direction: Cycle,
}

pub(crate) struct Navigation {
    pub(crate) scope: TabScope,
    pub(crate) pane: Uuid,
    order: Vec<Uuid>,
}

impl Navigation {
    pub(crate) fn read(document: &SessionDocument, pane: Uuid) -> Option<Self> {
        for workspace in &document.snapshot().workspaces {
            for tab in &workspace.tabs {
                if !tab
                    .panes
                    .iter()
                    .any(|entry| entry.id == pane && entry.content.terminal().is_some())
                {
                    continue;
                }
                let terminals: HashSet<_> = tab
                    .panes
                    .iter()
                    .filter(|entry| entry.content.terminal().is_some())
                    .map(|entry| entry.id)
                    .collect();
                let mut order = Vec::with_capacity(terminals.len());
                collect(&tab.layout, &terminals, &mut order);
                return Some(Self {
                    scope: TabScope {
                        workspace: workspace.id,
                        tab: tab.id,
                    },
                    pane,
                    order,
                });
            }
        }
        None
    }

    pub(crate) fn refresh(&mut self, document: &SessionDocument) -> Option<()> {
        let current = Self::read(document, self.pane)?;
        if current.scope.workspace != self.scope.workspace {
            return None;
        }
        *self = current;
        Some(())
    }

    pub(crate) fn candidate(&self, direction: Cycle) -> Option<Uuid> {
        if self.order.len() < 2 {
            return None;
        }
        let position = self.order.iter().position(|&pane| pane == self.pane)?;
        let next = match direction {
            Cycle::Next => (position + 1) % self.order.len(),
            Cycle::Previous => (position + self.order.len() - 1) % self.order.len(),
        };
        Some(self.order[next])
    }
}

pub(crate) fn collect(layout: &Layout, terminals: &HashSet<Uuid>, order: &mut Vec<Uuid>) {
    match layout {
        Layout::Pane { pane_id } => {
            if terminals.contains(pane_id) {
                order.push(*pane_id);
            }
        }
        Layout::Split { first, second, .. } => {
            collect(first, terminals, order);
            collect(second, terminals, order);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_domain::{AppBinding, Direction, Pane, PaneContent, Snapshot, Workspace};

    fn split(id: u128, first: Layout, second: Layout) -> Layout {
        Layout::Split {
            id: Uuid::from_u128(id),
            direction: Direction::Down,
            ratio: 0.5,
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    fn leaf(pane_id: Uuid) -> Layout {
        Layout::Pane { pane_id }
    }

    #[test]
    fn uses_the_split_order_and_skips_apps_in_the_current_tab() {
        let mut workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let tab = &mut workspace.tabs[0];
        let (first, second, third, app) = (
            tab.focused_pane_id,
            Uuid::from_u128(2),
            Uuid::from_u128(3),
            Uuid::from_u128(4),
        );
        let native = tab.panes[0].content.clone();
        for (id, content) in [
            (third, native.clone()),
            (second, native),
            (
                app,
                PaneContent::App {
                    binding: AppBinding {
                        id: Uuid::from_u128(14),
                        extension_key: "demo".into(),
                    },
                },
            ),
        ] {
            tab.panes.push(Pane {
                id,
                label: None,
                content,
            });
        }
        tab.layout = split(
            11,
            leaf(first),
            split(12, leaf(app), split(13, leaf(second), leaf(third))),
        );
        let expected = TabScope {
            workspace: workspace.id,
            tab: tab.id,
        };
        let separate = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let unrelated = separate.tabs[0].focused_pane_id;
        let document = SessionDocument::new(Snapshot {
            workspaces: vec![separate, workspace],
            ..Snapshot::empty(0)
        })
        .unwrap();
        let mut view = Navigation::read(&document, first).unwrap();
        assert_eq!(view.scope, expected);
        assert_eq!(view.candidate(Cycle::Next), Some(second));
        assert_eq!(view.candidate(Cycle::Previous), Some(third));
        let third_view = Navigation::read(&document, third).unwrap();
        assert_eq!(third_view.candidate(Cycle::Next), Some(first));
        assert_eq!(third_view.candidate(Cycle::Previous), Some(second));
        assert!(Navigation::read(&document, app).is_none());
        assert!(
            Navigation::read(&document, unrelated)
                .unwrap()
                .candidate(Cycle::Next)
                .is_none()
        );
        assert!(view.refresh(&SessionDocument::empty(1)).is_none());
    }
}
