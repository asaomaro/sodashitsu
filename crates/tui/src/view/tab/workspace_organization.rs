//! Keyboard-only organization of current workspace metadata.
use super::tab_management::draft::{Draft, Edit};
use super::*;
use crate::connection::workspace_organization::Outcome;
use crate::screen::pane_text;
use crate::tab_layout::Area;
use sodashitsu_domain::SessionDocument;
use sodashitsu_protocol::workspace_organization::{Destination, Direction, Request};

#[derive(Clone, Copy)]
enum Row {
    Group(Uuid),
    Workspace(Uuid),
}
enum Mode {
    List,
    Actions,
    Destination,
    Draft { group: Option<Uuid>, value: Draft },
    Confirm(Request),
}
fn rows(doc: &SessionDocument) -> Vec<Row> {
    let s = doc.snapshot();
    s.groups
        .iter()
        .flat_map(|g| {
            std::iter::once(Row::Group(g.id)).chain(
                s.workspaces
                    .iter()
                    .filter(move |w| w.group_id == Some(g.id))
                    .map(|w| Row::Workspace(w.id)),
            )
        })
        .chain(
            s.workspaces
                .iter()
                .filter(|w| w.group_id.is_none())
                .map(|w| Row::Workspace(w.id)),
        )
        .collect()
}
fn row_id(row: Row) -> Uuid {
    match row {
        Row::Group(id) | Row::Workspace(id) => id,
    }
}
fn neighboring(ids: &[Uuid], id: Uuid, dir: Direction) -> Option<Uuid> {
    let i = ids.iter().position(|v| *v == id)?;
    match dir {
        Direction::Previous => i.checked_sub(1).and_then(|n| ids.get(n)).copied(),
        Direction::Next => ids.get(i + 1).copied(),
    }
}
fn row_text(doc: &SessionDocument, row: Row) -> String {
    let s = doc.snapshot();
    match row {
        Row::Group(id) => s
            .groups
            .iter()
            .find(|g| g.id == id)
            .map(|g| {
                format!(
                    "Group {}  {}  {}",
                    id,
                    g.label,
                    if g.collapsed {
                        "[collapsed]"
                    } else {
                        "[expanded]"
                    }
                )
            })
            .unwrap_or_default(),
        Row::Workspace(id) => s
            .workspaces
            .iter()
            .find(|w| w.id == id)
            .map(|w| {
                format!(
                    "Workspace {}  {}  group: {}",
                    id,
                    w.label,
                    w.group_id
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "none".into())
                )
            })
            .unwrap_or_default(),
    }
}
fn action(doc: &SessionDocument, row: Row, key: &[u8]) -> Option<Request> {
    let s = doc.snapshot();
    let dir = match key {
        b"p" => Some(Direction::Previous),
        b"n" => Some(Direction::Next),
        _ => None,
    };
    match row {
        Row::Group(id) => {
            let g = s.groups.iter().find(|g| g.id == id)?;
            if key == b"c" {
                return Some(Request::SetCollapsed {
                    group_id: id,
                    expected_collapsed: g.collapsed,
                    collapsed: !g.collapsed,
                });
            }
            if key == b"d" {
                return Some(Request::DeleteGroup {
                    group_id: id,
                    expected_label: g.label.clone(),
                    expected_member_ids: s
                        .workspaces
                        .iter()
                        .filter(|w| w.group_id == Some(id))
                        .map(|w| w.id)
                        .collect(),
                });
            }
            let direction = dir?;
            let ids: Vec<_> = s.groups.iter().map(|g| g.id).collect();
            let neighbor = neighboring(&ids, id, direction)?;
            Some(Request::MoveGroup {
                group_id: id,
                direction,
                expected_neighbor_id: Some(neighbor),
            })
        }
        Row::Workspace(id) => {
            let w = s.workspaces.iter().find(|w| w.id == id)?;
            let direction = dir?;
            let ids: Vec<_> = s
                .workspaces
                .iter()
                .filter(|item| item.group_id == w.group_id)
                .map(|item| item.id)
                .collect();
            let neighbor = neighboring(&ids, id, direction)?;
            Some(Request::MoveWorkspace {
                workspace_id: id,
                expected_group_id: w.group_id,
                direction,
                expected_neighbor_id: Some(neighbor),
            })
        }
    }
}
fn target_label(id: Option<Uuid>) -> String {
    id.map(|value| value.to_string())
        .unwrap_or_else(|| "Ungrouped".into())
}
fn confirmation(req: &Request, width: usize) -> Vec<String> {
    let mut lines = vec![
        format!("Operation: {:?}", req.identity().0),
        format!("Target: {}", target_label(req.identity().1)),
    ];
    match req {
        Request::DeleteGroup {
            expected_label,
            expected_member_ids,
            ..
        } => {
            lines.push(format!("Delete group: {expected_label}"));
            lines.push("Workspaces remain and become ungrouped:".into());
            lines.extend(expected_member_ids.iter().map(ToString::to_string));
        }
        Request::CreateGroup { label, .. } => lines.push(format!("Name: {label}")),
        Request::RenameGroup {
            expected_label,
            label,
            ..
        } => {
            lines.push(format!("Current name: {expected_label}"));
            lines.push(format!("New name: {label}"));
        }
        Request::SetMembership { destination, .. } => lines.push(format!(
            "Destination: {}",
            destination
                .as_ref()
                .map(|d| format!("{} {}", d.group_id, d.expected_label))
                .unwrap_or_else(|| "none".into())
        )),
        _ => lines.push(format!("{req:?}")),
    }
    let width = width.max(1);
    lines
        .into_iter()
        .flat_map(|line| {
            let mut result = Vec::new();
            let mut part = String::new();
            let mut used = 0;
            for ch in line.chars() {
                let n = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
                if used + n > width && !part.is_empty() {
                    result.push(std::mem::take(&mut part));
                    used = 0;
                }
                part.push(ch);
                used += n;
            }
            result.push(part);
            result
        })
        .collect()
}
impl Viewer<'_> {
    pub(super) async fn organize_workspaces(&mut self) -> Result<Option<Exit>, Error> {
        if !self.tab_management_supported() {
            return Ok(None);
        }
        let active = self
            .active
            .and_then(|id| self.panes.get(&id))
            .map(|p| p.target);
        let proof = self.connection.restore_proof(active);
        let epoch = self.connection_epoch;
        let endpoint = self.endpoint;
        let session = self.session;
        self.suspend_for_switch().await?;
        let mut document = None;
        if let Some(exit) = self
            .signals
            .guard(self.terminal, async {
                document = endpoint.read_selection_state(session).await.ok();
                Ok(())
            })
            .await?
        {
            return Ok(Some(exit));
        }
        let Some(mut document) = document else {
            return self
                .recover_workspace_management(&proof, "Organization state unavailable")
                .await;
        };
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        let mut selected = rows(&document)
            .iter()
            .position(|r| row_id(*r) == self.connection.selection.scope.workspace)
            .unwrap_or(0);
        let mut mode = Mode::List;
        let mut destination = 0usize;
        let mut page = 0usize;
        let mut seen_pages = 0usize;
        let mut notice: Option<String> = None;
        let mut heartbeat = overlay_heartbeat();
        let mut current_overlay: Option<Overlay> = None;
        let mut last_size = None;
        loop {
            if self.connection_epoch != epoch || self.signals.machine_key.is_some() {
                return self
                    .recover_workspace_management(
                        &proof,
                        "Organization closed; current terminal changed",
                    )
                    .await;
            }
            let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
            if last_size != Some((size.columns, size.rows)) {
                page = 0;
                seen_pages = 0;
                last_size = Some((size.columns, size.rows));
            }
            let mut output = clear_and_heading(size, "Workspace organization", self.cursor_mode);
            let mut lines = Vec::new();
            if let Some(message) = &notice {
                lines.push(message.clone());
            }
            if let Some((op, id)) = self.organization_unknown {
                lines.push(format!(
                    "Outcome unknown: {op:?} {}; r reads current state only",
                    target_label(id)
                ));
            }
            let all = rows(&document);
            selected = selected.min(all.len().saturating_sub(1));
            match &mode {
                Mode::List => {
                    lines.push("Up/Down PageUp/PageDown: select  Enter: actions  n: new group  r: read current  Esc: close".into());
                    let capacity = size.rows.saturating_sub(lines.len() + 2).max(1);
                    let start = selected.saturating_sub(capacity - 1);
                    lines.extend(all.iter().enumerate().skip(start).take(capacity).map(
                        |(i, r)| {
                            format!(
                                "{} {}",
                                if i == selected { ">" } else { " " },
                                row_text(&document, *r)
                            )
                        },
                    ));
                }
                Mode::Actions => {
                    if let Some(row) = all.get(selected) {
                        lines.push(row_text(&document, *row));
                        lines.push(match row {Row::Group(_) => "r rename  c collapse/expand  p previous  n next  d delete  Esc back",Row::Workspace(_) => "m membership  p previous  n next  Ctrl+B W rename  Esc back"}.into());
                    }
                }
                Mode::Destination => {
                    lines.push("Select destination: Up/Down, Enter, Esc".into());
                    let mut choices: Vec<_> = document
                        .snapshot()
                        .groups
                        .iter()
                        .map(|g| format!("{} {}", g.id, g.label))
                        .collect();
                    choices.push("none".into());
                    let cap = size.rows.saturating_sub(lines.len() + 1).max(1);
                    let start = destination.saturating_sub(cap - 1);
                    lines.extend(
                        choices
                            .iter()
                            .enumerate()
                            .skip(start)
                            .take(cap)
                            .map(|(i, v)| {
                                format!("{} {}", if i == destination { ">" } else { " " }, v)
                            }),
                    );
                }
                Mode::Draft { value, .. } => {
                    lines.push("Group name; Enter continues, Esc cancels".into());
                    lines.push(value.text().into());
                }
                Mode::Confirm(req) => {
                    lines.push("Review all pages; PageUp/PageDown, y confirms, Esc cancels".into());
                    let detail = confirmation(req, size.columns);
                    let cap = size.rows.saturating_sub(lines.len() + 2).max(1);
                    let start = page * cap;
                    lines.extend(detail.iter().skip(start).take(cap).cloned());
                    lines.push(format!("Page {}/{}", page + 1, detail.len().div_ceil(cap)));
                }
            }
            for (i, line) in lines.iter().enumerate() {
                pane_text(
                    &mut output,
                    Area {
                        column: 0,
                        row: i + 1,
                        width: size.columns,
                        height: usize::from(i + 1 < size.rows),
                    },
                    line,
                );
            }
            let desired_overlay = if matches!(mode, Mode::Confirm(_)) {
                Overlay::TabManagementClose
            } else {
                Overlay::TabManagementRename
            };
            let result = if current_overlay == Some(desired_overlay) {
                self.write(&output, None).await?
            } else {
                self.signals.tab_management_keys.clear();
                self.write_overlay(&output, desired_overlay).await?
            };
            if result.is_some() {
                return Ok(result);
            }
            current_overlay = Some(desired_overlay);
            if matches!(mode, Mode::Confirm(_)) && page == seen_pages {
                seen_pages += 1;
            }
            match self.paused_overlay_event(&mut heartbeat).await {
                Ok(OverlayEvent::Exit(exit)) => return Ok(Some(exit)),
                Ok(OverlayEvent::WaitingChanged) if matches!(mode, Mode::List) => {
                    let selected_id = all.get(selected).copied().map(row_id);
                    let mut fresh = None;
                    if let Some(exit) = self
                        .signals
                        .guard(self.terminal, async {
                            fresh = endpoint.read_selection_state(session).await.ok();
                            Ok(())
                        })
                        .await?
                    {
                        return Ok(Some(exit));
                    }
                    if let Some(doc) = fresh {
                        document = doc;
                        if let Some(id) = selected_id {
                            selected = rows(&document)
                                .iter()
                                .position(|r| row_id(*r) == id)
                                .unwrap_or(0);
                        }
                    }
                }
                Ok(_) => (),
                Err(_) => {
                    return self
                        .recover_workspace_management(&proof, "Organization display interrupted")
                        .await;
                }
            }
            let all = rows(&document);
            selected = selected.min(all.len().saturating_sub(1));
            let keys = std::mem::take(&mut self.signals.tab_management_keys);
            let single_key = keys.len() == 1;
            for key in keys {
                if matches!(key, TabManagementKey::Cancel) {
                    if matches!(mode, Mode::List) {
                        return self
                            .recover_workspace_management(&proof, "Organization closed")
                            .await;
                    }
                    mode = Mode::List;
                    page = 0;
                    seen_pages = 0;
                    continue;
                }
                if let Mode::Draft { group, value } = &mut mode {
                    if let Some(edit) = super::tab_management::draft::input_key(key) {
                        if value.edit(edit) == Edit::Confirm && value.valid() {
                            let label = value.text().to_owned();
                            let request = if let Some(id) = *group {
                                let Some(g) =
                                    document.snapshot().groups.iter().find(|g| g.id == id)
                                else {
                                    continue;
                                };
                                Request::RenameGroup {
                                    group_id: id,
                                    expected_label: g.label.clone(),
                                    label,
                                }
                            } else {
                                let Ok(id) = sodashitsu_domain::new_id() else {
                                    continue;
                                };
                                Request::CreateGroup {
                                    group_id: id,
                                    label,
                                }
                            };
                            mode = Mode::Confirm(request);
                            page = 0;
                            seen_pages = 0;
                        }
                    }
                    continue;
                }
                let TabManagementKey::Key(bytes) = key else {
                    continue;
                };
                match &mut mode {
                    Mode::List => match bytes.as_slice() {
                        b"\x1b[A" | b"\x1bOA" => selected = selected.saturating_sub(1),
                        b"\x1b[B" | b"\x1bOB" => {
                            selected = (selected + 1).min(all.len().saturating_sub(1))
                        }
                        b"\x1b[5~" => {
                            selected = selected.saturating_sub(size.rows.saturating_sub(3).max(1))
                        }
                        b"\x1b[6~" => {
                            selected = (selected + size.rows.saturating_sub(3).max(1))
                                .min(all.len().saturating_sub(1))
                        }
                        b"\r" | b"\n" if !all.is_empty() => mode = Mode::Actions,
                        b"n" if (self.organization_unknown.is_none()
                            || self.organization_observed) =>
                        {
                            mode = Mode::Draft {
                                group: None,
                                value: Draft::new(String::new()),
                            }
                        }
                        b"r" => {
                            let mut fresh = None;
                            if let Some(exit) = self
                                .signals
                                .guard(self.terminal, async {
                                    fresh = endpoint.read_selection_state(session).await.ok();
                                    Ok(())
                                })
                                .await?
                            {
                                return Ok(Some(exit));
                            }
                            self.signals.tab_management_keys.clear();
                            if let Some(doc) = fresh {
                                document = doc;
                                self.organization_observed = true;
                                if let Some((_, id)) = self.organization_unknown {
                                    if let Some(i) =
                                        rows(&document).iter().position(|r| Some(row_id(*r)) == id)
                                    {
                                        selected = i;
                                        notice = Some(format!(
                                            "Current state for {}; original outcome remains unknown",
                                            target_label(id)
                                        ));
                                    } else {
                                        notice = Some(format!(
                                            "Target {} absent now; original outcome remains unknown",
                                            target_label(id)
                                        ));
                                    }
                                }
                            }
                        }
                        _ => (),
                    },
                    Mode::Actions => {
                        if let Some(row) = all.get(selected).copied() {
                            match (row, bytes.as_slice()) {
                                (Row::Group(id), b"r") => {
                                    if let Some(g) =
                                        document.snapshot().groups.iter().find(|g| g.id == id)
                                    {
                                        mode = Mode::Draft {
                                            group: Some(id),
                                            value: Draft::new(g.label.clone()),
                                        };
                                    }
                                }
                                (Row::Workspace(_), b"m") => {
                                    destination = 0;
                                    mode = Mode::Destination;
                                }
                                _ => {
                                    if let Some(req) = action(&document, row, &bytes) {
                                        mode = Mode::Confirm(req);
                                        page = 0;
                                        seen_pages = 0;
                                    }
                                }
                            }
                        }
                    }
                    Mode::Destination => match bytes.as_slice() {
                        b"\x1b[A" | b"\x1bOA" => destination = destination.saturating_sub(1),
                        b"\x1b[B" | b"\x1bOB" => {
                            destination = (destination + 1).min(document.snapshot().groups.len())
                        }
                        b"\r" | b"\n" => {
                            if let Some(Row::Workspace(id)) = all.get(selected).copied() {
                                if let Some(w) =
                                    document.snapshot().workspaces.iter().find(|w| w.id == id)
                                {
                                    let dest =
                                        document.snapshot().groups.get(destination).map(|g| {
                                            Destination {
                                                group_id: g.id,
                                                expected_label: g.label.clone(),
                                            }
                                        });
                                    mode = Mode::Confirm(Request::SetMembership {
                                        workspace_id: id,
                                        expected_group_id: w.group_id,
                                        destination: dest,
                                    });
                                    page = 0;
                                    seen_pages = 0;
                                }
                            }
                        }
                        _ => (),
                    },
                    Mode::Confirm(req) => {
                        let detail = confirmation(req, size.columns);
                        let cap = size
                            .rows
                            .saturating_sub(
                                3 + usize::from(self.organization_unknown.is_some())
                                    + usize::from(notice.is_some()),
                            )
                            .max(1);
                        let pages = detail.len().div_ceil(cap);
                        match bytes.as_slice() {
                            b"\x1b[5~" => page = page.saturating_sub(1),
                            b"\x1b[6~" => page = (page + 1).min(pages.saturating_sub(1)),
                            b"y" if single_key
                                && page + 1 >= pages
                                && seen_pages >= pages
                                && size.rows
                                    >= 4 + usize::from(self.organization_unknown.is_some())
                                        + usize::from(notice.is_some())
                                && size.columns >= 36
                                && (self.organization_unknown.is_none()
                                    || self.organization_observed) =>
                            {
                                let request = req.clone();
                                self.organization_unknown = Some(request.identity());
                                self.organization_observed = false;
                                self.suspend_for_switch().await?;
                                current_overlay = None;
                                let mut result = None;
                                if let Some(exit) = self
                                    .signals
                                    .guard(self.terminal, async {
                                        result = Some(
                                            endpoint.organize_workspace(session, &request).await,
                                        );
                                        Ok(())
                                    })
                                    .await?
                                {
                                    return Ok(Some(exit));
                                }
                                match result {
                                    Some(Ok(Outcome::Success)) => {
                                        self.organization_unknown = None;
                                        notice =
                                            Some("Change applied; current state follows".into());
                                    }
                                    Some(Ok(Outcome::Rejected)) => {
                                        self.organization_unknown = None;
                                        notice=Some("Change rejected; inspect current state and select again".into());
                                    }
                                    _ => {
                                        notice = Some(
                                            "Outcome unknown; r reads current state without retry"
                                                .into(),
                                        );
                                    }
                                }
                                let mut fresh = None;
                                if let Some(exit) = self
                                    .signals
                                    .guard(self.terminal, async {
                                        fresh = endpoint.read_selection_state(session).await.ok();
                                        Ok(())
                                    })
                                    .await?
                                {
                                    return Ok(Some(exit));
                                }
                                self.signals.tab_management_keys.clear();
                                if let Some(doc) = fresh {
                                    document = doc;
                                }
                                mode = Mode::List;
                                page = 0;
                                seen_pages = 0;
                                break;
                            }
                            _ => (),
                        }
                    }
                    Mode::Draft { .. } => unreachable!(),
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_organization_no_wrap() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        assert_eq!(neighboring(&[a, b], a, Direction::Previous), None);
        assert_eq!(neighboring(&[a, b], a, Direction::Next), Some(b));
    }
    #[test]
    fn workspace_organization_delete_confirmation_includes_every_member() {
        let group = Uuid::new_v4();
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let request = Request::DeleteGroup {
            group_id: group,
            expected_label: "作業".into(),
            expected_member_ids: vec![a, b],
        };
        let lines = confirmation(&request, 80).join("\n");
        assert!(lines.contains(&group.to_string()));
        assert!(lines.contains(&a.to_string()));
        assert!(lines.contains(&b.to_string()));
        assert!(lines.contains("remain"));
    }
}
