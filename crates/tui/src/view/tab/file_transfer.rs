//! State for the normal workspace file-transfer interaction.
use super::*;
use crate::connection::dropped_file::SaveOutcome;
use crate::file_source::FileInfo;

const MAX_FILES: usize = 8;
const MAX_PATH: usize = 4096;

#[derive(Default)]
struct Editor {
    paths: Vec<String>,
    input: String,
    selected: usize,
    inspected: Option<Vec<FileInfo>>,
    message: Option<&'static str>,
    results: bool,
    horizontal: usize,
    result_len: usize,
}

#[derive(Debug, PartialEq, Eq)]
enum EditEvent {
    Changed,
    Inspect,
    Confirm,
    Cancel,
    Edit,
    Results,
}

impl Editor {
    fn input(&mut self, keys: &[TabManagementKey]) -> EditEvent {
        if keys.iter().any(|k| matches!(k, TabManagementKey::Cancel)) {
            if self.results {
                self.results = false;
                return EditEvent::Changed;
            }
            return EditEvent::Cancel;
        }
        if self.results {
            for key in keys {
                match key {
                    TabManagementKey::Key(k) if k == b"\x1b[A" => {
                        self.selected = self.selected.saturating_sub(1)
                    }
                    TabManagementKey::Key(k) if k == b"\x1b[B" => {
                        self.selected = (self.selected + 1).min(self.result_len.saturating_sub(1))
                    }
                    TabManagementKey::Key(k) if k == b"\x1b[D" => {
                        self.horizontal = self.horizontal.saturating_sub(1)
                    }
                    TabManagementKey::Key(k) if k == b"\x1b[C" => {
                        self.horizontal = self.horizontal.saturating_add(1)
                    }
                    _ => {}
                }
            }
            return EditEvent::Changed;
        }
        if self.inspected.is_some() {
            if keys.len() == 1 {
                if let TabManagementKey::Key(k) = &keys[0] {
                    match k.as_slice() {
                        b"\x1b[A" | b"\x1bOA" => {
                            self.selected = self.selected.saturating_sub(1);
                            self.horizontal = 0;
                            return EditEvent::Changed;
                        }
                        b"\x1b[B" | b"\x1bOB" => {
                            self.selected =
                                (self.selected + 1).min(self.paths.len().saturating_sub(1));
                            self.horizontal = 0;
                            return EditEvent::Changed;
                        }
                        b"\x1b[D" | b"\x1bOD" => {
                            self.horizontal = self.horizontal.saturating_sub(1);
                            return EditEvent::Changed;
                        }
                        b"\x1b[C" | b"\x1bOC" => {
                            self.horizontal = self.horizontal.saturating_add(1);
                            return EditEvent::Changed;
                        }
                        _ => {}
                    }
                }
            }
            return if keys.len() == 1 && matches!(&keys[0], TabManagementKey::Key(k) if k == b"y") {
                EditEvent::Confirm
            } else if keys.len() == 1
                && matches!(&keys[0], TabManagementKey::Key(k) if k == b"\x7f" || k == b"\x08")
            {
                self.inspected = None;
                EditEvent::Edit
            } else {
                EditEvent::Changed
            };
        }
        for key in keys {
            match key {
                TabManagementKey::Key(k) if k == b"\x12" => {
                    self.results = true;
                    return EditEvent::Results;
                }
                TabManagementKey::Key(k) if k == b"\t" => {
                    if !self.input.is_empty() {
                        self.message = Some("Press Enter to add the path first");
                    } else if self.paths.is_empty() {
                        self.message = Some("Add a path first");
                    } else {
                        return EditEvent::Inspect;
                    }
                }
                TabManagementKey::Key(k) if k == b"\r" || k == b"\n" => {
                    if !self.input.starts_with('/')
                        || std::path::Path::new(&self.input).file_name().is_none()
                    {
                        self.message = Some("Enter an absolute file path");
                    } else if self.paths.len() == MAX_FILES {
                        self.message = Some("At most eight files");
                    } else {
                        self.paths.push(std::mem::take(&mut self.input));
                        self.selected = self.paths.len() - 1;
                        self.message = None;
                    }
                    return EditEvent::Changed;
                }
                TabManagementKey::Key(k) if k == b"\x7f" || k == b"\x08" => {
                    self.input.pop();
                }
                TabManagementKey::Key(k) if k == b"\x04" => {
                    if self.selected < self.paths.len() {
                        self.paths.remove(self.selected);
                        self.selected = self.selected.min(self.paths.len().saturating_sub(1));
                    }
                }
                TabManagementKey::Key(k) if k == b"\x1b[A" || k == b"\x1bOA" => {
                    self.selected = self.selected.saturating_sub(1)
                }
                TabManagementKey::Key(k) if k == b"\x1b[B" || k == b"\x1bOB" => {
                    self.selected = (self.selected + 1).min(self.paths.len().saturating_sub(1))
                }
                TabManagementKey::Key(k) | TabManagementKey::Paste(k) => {
                    if let Ok(s) = std::str::from_utf8(k) {
                        if !s.chars().any(|c| c.is_control() || matches!(c, '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')) && self.input.len() + s.len() <= MAX_PATH { self.input.push_str(s); }
                        else { self.message = Some("Invalid or too long path"); }
                    } else {
                        self.message = Some("Invalid path encoding");
                    }
                }
                _ => self.message = Some("Invalid input"),
            }
        }
        EditEvent::Changed
    }
    fn confirm_allowed(&mut self, remote: bool, available: bool) -> bool {
        if remote && !available {
            self.message = Some("Previous file transfer is still settling; try again");
            false
        } else {
            true
        }
    }

    fn frame(
        &self,
        size: crate::screen::Size,
        mode: CursorMode,
        destination: &[String; 2],
    ) -> String {
        let mut frame = clear_and_heading(size, "Send files", mode);
        let mut line = |row, text: &str| {
            crate::screen::pane_text(
                &mut frame,
                crate::tab_layout::Area {
                    column: 0,
                    row,
                    width: size.columns,
                    height: usize::from(row < size.rows),
                },
                text,
            )
        };
        line(1, &destination[0]);
        line(2, &destination[1]);
        if size.columns < 32 || size.rows < 8 {
            line(3, "Enlarge terminal / Esc: cancel");
            return frame;
        }
        if let Some(info) = &self.inspected {
            line(
                3,
                &format!(
                    "{} files / {} bytes",
                    info.len(),
                    info.iter().map(|f| f.size).sum::<u64>()
                ),
            );
        } else {
            line(3, &format!("Path: {}", self.input));
        }
        let capacity = size.rows.saturating_sub(6);
        let first = self.selected.saturating_add(1).saturating_sub(capacity);
        for (index, path) in self.paths.iter().enumerate().skip(first).take(capacity) {
            let suffix = self
                .inspected
                .as_ref()
                .and_then(|i| i.get(index))
                .map(|i| format!(" ({} bytes)", i.size))
                .unwrap_or_default();
            let visible: String = path
                .chars()
                .skip(if index == self.selected {
                    self.horizontal
                } else {
                    0
                })
                .collect();
            line(
                4 + index - first,
                &format!(
                    "{} {}{}",
                    if index == self.selected { ">" } else { " " },
                    visible,
                    suffix
                ),
            );
        }
        if let Some(message) = self.message {
            line(size.rows - 2, message);
        }
        line(
            size.rows - 1,
            if self.inspected.is_some() {
                "y: send / Backspace: edit / Esc: cancel"
            } else {
                "Enter: add / Ctrl+D: delete / Tab: inspect / Ctrl+R: results / Esc: cancel"
            },
        );
        frame
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PasteStatus {
    Unpasted,
    Pasted,
    Unknown,
}
#[derive(Debug)]
struct ResultRow {
    outcome: SaveOutcome,
    paste: PasteStatus,
}

// Only bounded, display-only data survives a viewer or connection change.
pub(super) struct DisplayResult {
    owner: Owner,
    pub(super) heading: String,
    paths: Vec<String>,
    rows: Vec<ResultRow>,
}

/// Build a single input request containing only whole quoted paths.
fn paste_prefix(paths: &[String], bracketed: bool) -> (Vec<u8>, usize) {
    let mut body = String::new();
    let mut count = 0;
    let overhead = if bracketed {
        crate::input::PASTE_OVERHEAD
    } else {
        0
    };
    for path in paths {
        let quoted = format!("'{}'", path.replace('\'', "'\\''"));
        let extra = quoted.len() + usize::from(!body.is_empty());
        if body.len() + extra + 1 + overhead > crate::connection::INPUT_REQUEST_BYTES {
            break;
        }
        if !body.is_empty() {
            body.push(' ');
        }
        body.push_str(&quoted);
        count += 1;
    }
    if count == 0 {
        return (Vec::new(), 0);
    }
    body.push(' ');
    let mut bytes = Vec::new();
    if bracketed {
        bytes.extend_from_slice(b"\x1b[200~");
    }
    bytes.extend_from_slice(body.as_bytes());
    if bracketed {
        bytes.extend_from_slice(b"\x1b[201~");
    }
    (bytes, count)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paste_keeps_complete_ordered_paths_and_quotes() {
        let paths = vec![
            "/a b".into(),
            "/c'd".into(),
            format!("/{}", "x".repeat(8192)),
        ];
        let (bytes, n) = paste_prefix(&paths, true);
        assert_eq!(n, 2);
        assert_eq!(bytes, b"\x1b[200~'/a b' '/c'\\''d' \x1b[201~");
    }
    #[test]
    fn confirmation_is_one_fresh_unmodified_key() {
        let mut editor = Editor::default();
        editor.inspected = Some(vec![]);
        assert_eq!(
            editor.input(&[TabManagementKey::Paste(b"y".to_vec())]),
            EditEvent::Changed
        );
        assert_eq!(
            editor.input(&[
                TabManagementKey::Key(b"y".to_vec()),
                TabManagementKey::Key(b"y".to_vec())
            ]),
            EditEvent::Changed
        );
        assert_eq!(
            editor.input(&[TabManagementKey::Key(b"y".to_vec())]),
            EditEvent::Confirm
        );
    }
    #[test]
    fn editor_add_delete_and_inspect_boundaries() {
        let mut editor = Editor::default();
        assert_eq!(
            editor.input(&[
                TabManagementKey::Paste(b"/first name".to_vec()),
                TabManagementKey::Key(b"\r".to_vec()),
                TabManagementKey::Key(b"\t".to_vec())
            ]),
            EditEvent::Changed
        );
        assert_eq!(editor.paths, ["/first name"]);
        assert_eq!(
            editor.input(&[TabManagementKey::Key(b"\t".to_vec())]),
            EditEvent::Inspect
        );
        editor.input(&[TabManagementKey::Key(b"\x04".to_vec())]);
        assert!(editor.paths.is_empty());
    }
    #[test]
    fn target_identity_allows_new_buffer_but_not_new_run_or_socket() {
        use crate::scrollback::BufferKind;
        let owner = Owner {
            realm: None,
            connection_epoch: Uuid::from_u128(1),
            scope: TabScope {
                workspace: Uuid::from_u128(2),
                tab: Uuid::from_u128(3),
            },
            target: Target {
                pane_id: Uuid::from_u128(4),
                run_id: Uuid::from_u128(5),
            },
            buffer: BufferKind::Normal,
        };
        let mut next = owner;
        next.buffer = BufferKind::Alternate;
        assert!(same_target(owner, next));
        next.target.run_id = Uuid::from_u128(6);
        assert!(!same_target(owner, next));
        next = owner;
        next.connection_epoch = Uuid::from_u128(7);
        assert!(!same_target(owner, next));
        next = owner;
        next.realm = Some(crate::connection::machine::MachineRealm {
            runtime_id: Uuid::from_u128(8),
            machine_id: Uuid::from_u128(9),
            profile_generation: Uuid::from_u128(10),
            peer_instance_id: Uuid::from_u128(11),
            scope_id: Uuid::from_u128(12),
        });
        assert!(!same_target(owner, next));
    }
    #[test]
    fn remote_hold_is_remaining_time_and_never_zero_or_late() {
        let now = Instant::now();
        assert_eq!(
            remaining_hold_ms(now + Duration::from_secs(30), now),
            Some(20_000)
        );
        assert_eq!(
            remaining_hold_ms(now + Duration::from_millis(1234), now),
            Some(1234)
        );
        assert_eq!(
            remaining_hold_ms(now + Duration::from_micros(999), now),
            None
        );
        assert_eq!(remaining_hold_ms(now, now), None);
    }

    #[test]
    fn sent_prefix_alone_gets_ack_or_unknown() {
        use crate::scrollback::BufferKind;
        let owner = Owner {
            realm: None,
            connection_epoch: Uuid::from_u128(1),
            scope: TabScope {
                workspace: Uuid::from_u128(2),
                tab: Uuid::from_u128(3),
            },
            target: Target {
                pane_id: Uuid::from_u128(4),
                run_id: Uuid::from_u128(5),
            },
            buffer: BufferKind::Normal,
        };
        for (ack, expected) in [
            (Some(true), PasteStatus::Pasted),
            (Some(false), PasteStatus::Unpasted),
            (None, PasteStatus::Unknown),
        ] {
            let mut file = Transfer {
                bundle: Uuid::new_v4(),
                owner,
                paths: vec![],
                info: vec![],
                rows: (0..3)
                    .map(|i| ResultRow {
                        outcome: SaveOutcome::Saved(format!("/{i}")),
                        paste: PasteStatus::Unpasted,
                    })
                    .collect(),
                deadline: Instant::now(),
                phase: Phase::PasteAck,
                row: 0,
                offset: 0,
                sent: 0,
                transfer: Uuid::new_v4(),
                last: false,
                outstanding: 0,
                next_chunk: Instant::now(),
                read_pending: false,
                local: None,
                sent_prefix: 2,
                block: None,
                credit: false,
                reason: "complete",
                remote_started: false,
            };
            file.record_ack(ack);
            assert_eq!(file.rows[0].paste, expected);
            assert_eq!(file.rows[1].paste, expected);
            assert_eq!(file.rows[2].paste, PasteStatus::Unpasted);
        }
    }
}

#[cfg(test)]
pub(super) fn test_returning_transfer(owner: Owner, bundle: Uuid) -> Transfer {
    let mut file = test_remote_transfer(owner, bundle, Uuid::new_v4());
    file.phase = Phase::Returning;
    file.remote_started = false;
    file.read_pending = false;
    file
}

#[cfg(test)]
pub(super) fn test_pipeline_transfer(owner: Owner, bundle: Uuid, transfer: Uuid) -> Transfer {
    let mut file = test_remote_transfer(owner, bundle, transfer);
    file.phase = Phase::Begin;
    file.info[0].size = 20;
    file.offset = 4;
    file.block = Some(vec![1; 4]);
    file.read_pending = false;
    file
}

#[cfg(test)]
pub(super) fn test_empty_transfer(owner: Owner, bundle: Uuid, transfer: Uuid) -> Transfer {
    let mut file = test_pipeline_transfer(owner, bundle, transfer);
    file.info[0].size = 0;
    file.offset = 0;
    file.block = Some(Vec::new());
    file.last = true;
    file
}

#[cfg(test)]
pub(super) fn test_allow_next_chunk(file: &mut Transfer) {
    file.next_chunk = Instant::now();
}

#[cfg(test)]
pub(super) fn test_expire(file: &mut Transfer) {
    file.deadline = Instant::now() - Duration::from_millis(1);
}

#[cfg(test)]
pub(super) fn test_outstanding(file: &Transfer) -> usize {
    file.outstanding
}

#[cfg(test)]
pub(super) fn test_rechecking_transfer(owner: Owner, bundle: Uuid) -> Transfer {
    let mut file = test_returning_transfer(owner, bundle);
    file.phase = Phase::Recheck;
    file.read_pending = true;
    file
}

#[cfg(test)]
pub(super) fn test_waiting_ack(owner: Owner) -> Transfer {
    let mut file = test_returning_transfer(owner, Uuid::new_v4());
    file.paths = vec!["/first".into(), "/second".into()];
    file.rows = vec![
        ResultRow {
            outcome: SaveOutcome::Saved("/saved/first".into()),
            paste: PasteStatus::Unpasted,
        },
        ResultRow {
            outcome: SaveOutcome::Saved("/saved/second".into()),
            paste: PasteStatus::Unpasted,
        },
    ];
    file.sent_prefix = 2;
    file.phase = Phase::PasteAck;
    file
}

#[cfg(test)]
pub(super) fn test_first_waiting_ack(owner: Owner) -> Transfer {
    let mut file = test_waiting_ack(owner);
    file.sent_prefix = 1;
    file
}

#[cfg(test)]
pub(super) fn test_local_save_wait(owner: Owner) -> Transfer {
    let mut file = test_waiting_ack(owner);
    file.rows.pop();
    file.info.push(FileInfo {
        name: "second".into(),
        size: 1,
    });
    file.row = 1;
    file.phase = Phase::Reading;
    file.sent_prefix = 0;
    let (credit_tx, credit) = tokio::sync::mpsc::channel(1);
    let (data, data_rx) = tokio::sync::mpsc::channel(1);
    file.local = Some(LocalUpload {
        credit,
        data,
        future: Box::pin(async move {
            let _keep_open = (credit_tx, data_rx);
            pending().await
        }),
    });
    file
}

#[cfg(test)]
pub(super) fn test_reserved(file: &Transfer) -> bool {
    file.phase == Phase::Reserved
}

#[cfg(test)]
pub(super) fn test_rechecking(file: &Transfer) -> bool {
    file.phase == Phase::Recheck && file.read_pending
}

#[cfg(test)]
pub(super) fn test_remote_transfer(owner: Owner, bundle: Uuid, transfer: Uuid) -> Transfer {
    Transfer {
        bundle,
        owner,
        paths: vec!["/file".into()],
        info: vec![FileInfo {
            name: "file".into(),
            size: 1,
        }],
        rows: Vec::new(),
        deadline: Instant::now() + Duration::from_secs(20),
        phase: Phase::Reading,
        row: 0,
        offset: 0,
        sent: 0,
        transfer,
        last: false,
        outstanding: 0,
        next_chunk: Instant::now(),
        read_pending: true,
        local: None,
        sent_prefix: 0,
        block: None,
        credit: false,
        reason: "complete",
        remote_started: true,
    }
}

#[cfg(test)]
pub(super) fn test_confirm_gate(remote: bool, available: bool) -> (bool, Option<&'static str>) {
    let mut editor = Editor::default();
    let allowed = editor.confirm_allowed(remote, available);
    (allowed, editor.message)
}

pub(super) struct Transfer {
    bundle: Uuid,
    owner: Owner,
    paths: Vec<String>,
    info: Vec<FileInfo>,
    rows: Vec<ResultRow>,
    deadline: Instant,
    phase: Phase,
    row: usize,
    offset: u64,
    sent: u64,
    transfer: Uuid,
    last: bool,
    outstanding: usize,
    next_chunk: Instant,
    read_pending: bool,
    local: Option<LocalUpload>,
    sent_prefix: usize,
    block: Option<Vec<u8>>,
    credit: bool,
    reason: &'static str,
    remote_started: bool,
}

type UploadFuture = std::pin::Pin<Box<dyn Future<Output = SaveOutcome>>>;
struct LocalUpload {
    credit: tokio::sync::mpsc::Receiver<()>,
    data: tokio::sync::mpsc::Sender<Vec<u8>>,
    future: UploadFuture,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Returning,
    Reserved,
    Recheck,
    Begin,
    Reading,
    Commit,
    Paste,
    PasteAck,
    Done,
}

fn remaining_hold_ms(deadline: Instant, now: Instant) -> Option<u64> {
    let millis = deadline
        .checked_duration_since(now)?
        .as_millis()
        .min(20_000);
    (millis > 0).then_some(millis as u64)
}

pub(super) fn same_target(a: Owner, b: Owner) -> bool {
    a.realm == b.realm
        && a.connection_epoch == b.connection_epoch
        && a.scope == b.scope
        && a.target == b.target
}

impl Viewer<'_> {
    pub(super) fn retained_file_result(&self, owner: Owner) -> Option<&DisplayResult> {
        self.signals
            .file_result
            .as_ref()
            .filter(|result| same_target(result.owner, owner))
    }

    pub(super) async fn file_editor(&mut self) -> Result<Option<Exit>, Error> {
        let Some(owner) = self.witness.as_ref().map(|w| w.owner) else {
            if let Some(input) = self.signals.input.as_mut() {
                input.file_opening(false);
                input.set_priority_notice(Some(Cow::Borrowed("No painted running pane")));
            }
            return self.redraw().await;
        };
        if !self.endpoint.dropped_file_supported() {
            if let Some(input) = self.signals.input.as_mut() {
                input.file_opening(false);
                input.set_priority_notice(Some(Cow::Borrowed(
                    "File transfer unavailable on this machine",
                )));
            }
            return self.redraw().await;
        }
        if let Some(input) = self.signals.input.as_mut() {
            input.file_opening(false);
        }
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        let short = |id: Uuid| id.simple().to_string()[..8].to_owned();
        let destination = [
            format!(
                "{} WS:{} tab:{}",
                self.machine_label.chars().take(8).collect::<String>(),
                short(owner.scope.workspace),
                short(owner.scope.tab)
            ),
            format!(
                "pane:{} run:{}",
                short(owner.target.pane_id),
                short(owner.target.run_id)
            ),
        ];
        let mut editor = Editor::default();
        editor.result_len = self
            .file
            .as_ref()
            .filter(|f| same_target(f.owner, owner))
            .map_or_else(
                || {
                    self.retained_file_result(owner)
                        .map_or(0, |r| r.paths.len())
                },
                |f| f.paths.len(),
            );
        let mut source = None;
        let mut heartbeat = overlay_heartbeat();
        loop {
            let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
            let frame = if editor.results {
                self.file
                    .as_ref()
                    .filter(|f| same_target(f.owner, owner))
                    .map(|f| {
                        f.result_frame(size, self.cursor_mode, editor.selected, editor.horizontal)
                    })
                    .or_else(|| {
                        self.retained_file_result(owner).map(|r| {
                            r.result_frame(
                                size,
                                self.cursor_mode,
                                editor.selected,
                                editor.horizontal,
                            )
                        })
                    })
                    .unwrap_or_else(|| {
                        clear_and_heading(size, "No file result / Esc: back", self.cursor_mode)
                    })
            } else {
                editor.frame(size, self.cursor_mode, &destination)
            };
            if let Some(exit) = self.write_overlay(&frame, Overlay::FileTransfer).await? {
                if let Some(id) = source {
                    let _ = self.source.retire(id);
                }
                return Ok(Some(exit));
            }
            let painted = (size.columns, size.rows);
            loop {
                let event = match self.paused_overlay_event(&mut heartbeat).await {
                    Ok(event) => event,
                    Err(error) => {
                        if let Some(id) = source {
                            let _ = self.source.retire(id);
                        }
                        return Err(error);
                    }
                };
                match event {
                    OverlayEvent::Exit(exit) => {
                        if let Some(id) = source {
                            let _ = self.source.retire(id);
                        }
                        return Ok(Some(exit));
                    }
                    OverlayEvent::Redraw | OverlayEvent::WaitingChanged => break,
                    OverlayEvent::Activity => {}
                }
                let keys = std::mem::take(&mut self.signals.tab_management_keys);
                if keys.is_empty() {
                    continue;
                }
                let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                if (size.columns, size.rows) != painted || size.columns < 32 || size.rows < 8 {
                    if keys.iter().any(|k| matches!(k, TabManagementKey::Cancel)) {
                        if let Some(id) = source {
                            let _ = self.source.retire(id);
                        }
                        return self.resume_paused_tab().await;
                    }
                    break;
                }
                match editor.input(&keys) {
                    EditEvent::Cancel => {
                        if let Some(id) = source {
                            let _ = self.source.retire(id);
                        }
                        return self.resume_paused_tab().await;
                    }
                    EditEvent::Edit => {
                        if let Some(id) = source.take() {
                            let _ = self.source.retire(id);
                        }
                        break;
                    }
                    EditEvent::Changed | EditEvent::Results => break,
                    EditEvent::Inspect => {
                        match self.source.start(editor.paths.clone()) {
                            Ok(id) => {
                                source = Some(id);
                                let (reply, exit) =
                                    match self.inspect_source(id, &mut heartbeat).await {
                                        Ok(value) => value,
                                        Err(error) => {
                                            let _ = self.source.retire(id);
                                            return Err(error);
                                        }
                                    };
                                if let Some(exit) = exit {
                                    let _ = self.source.retire(id);
                                    return Ok(Some(exit));
                                }
                                match reply {
                                    Some(crate::file_source::Reply::Inspected(info))
                                        if info.len() == editor.paths.len() =>
                                    {
                                        editor.inspected = Some(info);
                                        editor.message = None;
                                    }
                                    _ => {
                                        let _ = self.source.retire(id);
                                        source = None;
                                        editor.message =
                                            Some("File inspection failed or cancelled");
                                    }
                                }
                            }
                            Err(_) => editor.message = Some("File reader busy or unavailable"),
                        }
                        break;
                    }
                    EditEvent::Confirm => {
                        if !editor
                            .confirm_allowed(self.signals.remote, self.connection.file_available())
                        {
                            break;
                        }
                        let Some(bundle) = source.take() else {
                            editor.inspected = None;
                            break;
                        };
                        let info = editor.inspected.take().expect("confirmed inspection");
                        self.signals.file_result = None;
                        *self.signals.file_report.lock().expect("file report lock") = None;
                        self.file = Some(Transfer {
                            bundle,
                            owner,
                            paths: editor.paths,
                            info,
                            rows: Vec::new(),
                            deadline: Instant::now() + Duration::from_secs(20),
                            phase: Phase::Returning,
                            row: 0,
                            offset: 0,
                            sent: 0,
                            transfer: Uuid::new_v4(),
                            last: false,
                            outstanding: 0,
                            next_chunk: Instant::now(),
                            read_pending: false,
                            local: None,
                            sent_prefix: 0,
                            block: None,
                            credit: false,
                            reason: "complete",
                            remote_started: false,
                        });
                        return self.resume_paused_tab().await;
                    }
                }
            }
        }
    }

    async fn inspect_source(
        &mut self,
        id: Uuid,
        heartbeat: &mut Interval,
    ) -> Result<(Option<crate::file_source::Reply>, Option<Exit>), Error> {
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        if let Some(exit) = self
            .write_overlay(
                &clear_and_heading(size, "Inspecting files / Esc: cancel", self.cursor_mode),
                Overlay::FileTransfer,
            )
            .await?
        {
            return Ok((None, Some(exit)));
        }
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let control = self.connection.control_at();
            tokio::select! {
                biased;
                _ = self.signals.stop.wait() => return Ok((None, Some(Exit::Signal))),
                _ = expiry(Some(deadline)) => return Ok((None, None)),
                _ = expiry(control) => { self.connection.send_control().await?; }
                _ = heartbeat.tick() => { self.connection.keepalive().await?; }
                _ = self.signals.resize.recv() => { self.terminal.resized().await.map_err(|_| Error::TerminalIo)?; }
                reply = self.source.poll_reply(id) => return Ok((reply.ok(), None)),
                event = self.connection.receive() => match event? {
                    TabEvent::QuestionChanged | TabEvent::WaitingChanged | TabEvent::MetadataChanged | TabEvent::FileChanged => {},
                    _ => return Err(connection::Error::Protocol.into()),
                },
                outer = keyboard(self.terminal, &mut self.signals.quit_prefix, self.signals.input.as_ref(), false) => {
                    if let Some(exit) = self.signals.handle_outer(outer?) { return Ok((None, Some(exit))); }
                    if std::mem::take(&mut self.signals.tab_management_keys).iter().any(|k| matches!(k, TabManagementKey::Cancel)) { return Ok((None, None)); }
                }
            }
        }
    }
}

pub(super) enum FileEvent {
    Source(std::io::Result<crate::file_source::Reply>),
    Credit(Option<()>),
    Saved(SaveOutcome),
    Deadline,
    Pace,
}

impl Transfer {
    pub(super) fn waiting_for_source(&self) -> Option<Uuid> {
        self.read_pending.then_some(self.bundle)
    }
    pub(super) fn timer(&self) -> Option<Instant> {
        if matches!(self.phase, Phase::Done | Phase::PasteAck) {
            None
        } else {
            Some(self.deadline)
        }
    }
    pub(super) fn pace(&self) -> Option<Instant> {
        (self.phase == Phase::Reading
            && self.local.is_none()
            && self.block.is_some()
            && self.outstanding < 4)
            .then_some(self.next_chunk)
    }
    pub(super) async fn local_event(&mut self) -> FileEvent {
        match self.local.as_mut() {
            Some(local) => tokio::select! {
                biased;
                result = &mut local.future => FileEvent::Saved(result),
                credit = local.credit.recv(), if !self.credit => FileEvent::Credit(credit),
            },
            None => pending().await,
        }
    }
}

impl Viewer<'_> {
    // Only a live file reservation owns the queued input. A completed file
    // must never make an unrelated later input eligible for discard.
    pub(super) fn seal_file_for_disconnect(&mut self, reason: &'static str) {
        let owns_input = self.file_active() || self.file_seal_pending;
        if !owns_input {
            if self.file.as_ref().is_some_and(|f| f.phase == Phase::Done) {
                self.preserve_file_result();
            }
            return;
        }
        if let Some(file) = self.file.as_mut() {
            if file.reason == "complete" {
                file.reason = if Instant::now() >= file.deadline {
                    "deadline"
                } else {
                    reason
                };
            }
            if file.phase == Phase::PasteAck {
                file.record_ack(None);
            } else if (file.local.is_some() || file.phase == Phase::Commit)
                && file.rows.len() == file.row
            {
                file.rows.push(ResultRow {
                    outcome: SaveOutcome::Unknown(
                        crate::connection::dropped_file::FailureReason::OutcomeUnknown,
                    ),
                    paste: PasteStatus::Unpasted,
                });
            }
            self.connection.file_retire(file.bundle);
            let _ = self.source.retire(file.bundle);
            file.local = None;
            file.read_pending = false;
            file.phase = Phase::Done;
        }
        if let Some(input) = self.signals.input.as_mut() {
            input.begin_switch();
        }
        self.file_release_pending = false;
        self.file_seal_pending = false;
        self.file_sealed_socket = true;
        self.signals.file_origin = None;
        self.signals.file_toggle = None;
        self.witness = None;
        self.preserve_file_result();
    }

    pub(super) fn preserve_file_result(&mut self) {
        if let Some(file) = self.file.take() {
            let heading = file.heading();
            *self.signals.file_report.lock().expect("file report lock") = Some(heading.clone());
            self.signals.file_result = Some(DisplayResult {
                owner: file.owner,
                heading,
                paths: file.paths,
                rows: file.rows,
            });
        }
    }

    pub(super) fn reserve_file(&mut self) {
        let Some(file) = self.file.as_mut().filter(|f| f.phase == Phase::Returning) else {
            return;
        };
        if !self
            .witness
            .as_ref()
            .is_some_and(|w| same_target(file.owner, w.owner))
        {
            return;
        }
        if self
            .signals
            .input
            .as_mut()
            .is_some_and(Interactive::reserve_file_paste)
        {
            file.phase = Phase::Reserved;
        }
    }

    pub(super) fn start_file(&mut self) {
        let Some(file) = self.file.as_mut().filter(|f| f.phase == Phase::Reserved) else {
            return;
        };
        if self.source.recheck(file.bundle).is_err() {
            self.finish_file(false);
        } else {
            file.phase = Phase::Recheck;
            file.read_pending = true;
        }
    }

    pub(super) fn finish_file(&mut self, paste: bool) {
        if let Some(file) = self.file.as_mut() {
            let _ = self.source.retire(file.bundle);
            file.read_pending = false;
            file.local = None;
            if !paste {
                self.connection.file_retire(file.bundle);
            }
            let prior = file.phase;
            file.phase = if paste { Phase::Paste } else { Phase::Done };
            if !paste {
                self.file_release_pending = true;
                self.witness = None;
                if let Some(input) = self.signals.input.as_mut() {
                    if matches!(prior, Phase::Reserved | Phase::Returning) {
                        input.cancel_file_reservation();
                    } else {
                        input.drop_taken();
                    }
                }
            }
        }
    }

    async fn next_file_row(&mut self) {
        let Some(file) = self.file.as_mut() else {
            return;
        };
        file.row += 1;
        file.offset = 0;
        file.sent = 0;
        file.last = false;
        file.outstanding = 0;
        file.block = None;
        file.credit = false;
        file.local = None;
        if file.row == file.info.len() {
            self.finish_file(true);
            return;
        }
        file.transfer = Uuid::new_v4();
        file.remote_started = false;
        if self.source.read_next(file.bundle, file.row).is_err() {
            self.finish_file(true);
        } else {
            file.phase = Phase::Reading;
            file.read_pending = true;
        }
    }

    pub(super) async fn file_event(&mut self, event: FileEvent) -> Result<(), Error> {
        use crate::connection::dropped_file::{FailureReason, FileKind};
        let Some(file) = self.file.as_mut() else {
            return Ok(());
        };
        match event {
            FileEvent::Deadline => {
                self.cancel_file("deadline").await?;
            }
            FileEvent::Source(reply) => {
                file.read_pending = false;
                match reply {
                    Ok(crate::file_source::Reply::Rechecked) if file.phase == Phase::Recheck => {
                        if self.source.read_next(file.bundle, file.row).is_err() {
                            self.finish_file(false);
                        } else {
                            file.phase = Phase::Reading;
                            file.read_pending = true;
                        }
                    }
                    Ok(crate::file_source::Reply::Block {
                        row,
                        offset,
                        bytes,
                        last,
                    }) if file.phase == Phase::Reading
                        && row == file.row
                        && offset == file.offset =>
                    {
                        file.offset = file.offset.saturating_add(bytes.len() as u64);
                        file.last = last;
                        if file.offset > file.info[row].size
                            || (last && file.offset != file.info[row].size)
                        {
                            self.finish_with_remote_cancel(true).await?;
                            return Ok(());
                        }
                        file.block = Some(bytes);
                        if last && row + 1 == file.info.len() {
                            let _ = self.source.retire(file.bundle);
                        }
                        if file.sent == 0 && file.local.is_none() && file.outstanding == 0 {
                            if self.signals.remote {
                                use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
                                let Some(hold_ms) =
                                    remaining_hold_ms(file.deadline, Instant::now())
                                else {
                                    self.cancel_file("deadline").await?;
                                    return Ok(());
                                };
                                if !self.connection.file_available() {
                                    self.finish_file(false);
                                    if let Some(input) = self.signals.input.as_mut() {
                                        input.set_notice(Some(
                                            "Previous file transfer is still settling; try again",
                                        ));
                                    }
                                    return Ok(());
                                }
                                let params = serde_json::json!({ "transfer_id": file.transfer, "workspace_id": file.owner.scope.workspace,
                                    "pane_id": file.owner.target.pane_id, "run_id": file.owner.target.run_id,
                                    "name_base64": URL_SAFE_NO_PAD.encode(&file.info[row].name), "size": file.info[row].size, "hold_ms": hold_ms });
                                let send = self.connection.file_send(
                                    file.bundle,
                                    file.transfer,
                                    FileKind::Begin,
                                    params,
                                );
                                let result = tokio::time::timeout_at(file.deadline, send).await;
                                if !matches!(&result, Ok(Ok(()))) {
                                    file.reason = if result.is_err() {
                                        "deadline"
                                    } else {
                                        "connection lost"
                                    };
                                    self.file_seal_pending = true;
                                    self.finish_file(false);
                                    return Err(connection::Error::Transport.into());
                                }
                                file.remote_started = true;
                                file.phase = Phase::Begin;
                            } else {
                                let (credit, data, future) =
                                    crate::connection::dropped_file::local_upload(
                                        self.endpoint,
                                        self.session.to_owned(),
                                        self.connection.management_connection_id(),
                                        file.owner.target,
                                        file.info[row].name.clone(),
                                        file.info[row].size,
                                    );
                                file.local = Some(LocalUpload {
                                    credit,
                                    data,
                                    future: Box::pin(future),
                                });
                                if file.info[row].size == 0 {
                                    file.credit = true;
                                }
                            }
                        }
                    }
                    _ => {
                        let outcome = if file.local.is_some() {
                            SaveOutcome::Unknown(FailureReason::Changed)
                        } else {
                            SaveOutcome::Failed(FailureReason::Changed)
                        };
                        file.rows.push(ResultRow {
                            outcome,
                            paste: PasteStatus::Unpasted,
                        });
                        self.finish_with_remote_cancel(true).await?;
                    }
                }
            }
            FileEvent::Credit(Some(())) => {
                file.credit = true;
            }
            FileEvent::Credit(None) => {
                file.rows.push(ResultRow {
                    outcome: SaveOutcome::Unknown(FailureReason::Transport),
                    paste: PasteStatus::Unpasted,
                });
                self.finish_file(true);
            }
            FileEvent::Saved(outcome) => {
                let success = matches!(outcome, SaveOutcome::Saved(_));
                let changed = matches!(
                    outcome,
                    SaveOutcome::Unknown(FailureReason::Changed)
                        | SaveOutcome::Failed(FailureReason::Changed)
                );
                let invalid = matches!(
                    outcome,
                    SaveOutcome::Unknown(FailureReason::Unauthorized | FailureReason::Changed)
                        | SaveOutcome::Failed(FailureReason::Unauthorized | FailureReason::Changed)
                );
                file.rows.push(ResultRow {
                    outcome,
                    paste: PasteStatus::Unpasted,
                });
                if success {
                    self.next_file_row().await;
                } else if invalid {
                    file.reason = if changed {
                        "target changed"
                    } else {
                        "authorization expired"
                    };
                    self.file_seal_pending = true;
                    self.finish_file(false);
                    if let Some(input) = self.signals.input.as_mut() {
                        input.begin_switch();
                    }
                    return Err((if changed {
                        connection::Error::PaneUnavailable
                    } else {
                        connection::Error::Unauthorized
                    })
                    .into());
                } else {
                    self.finish_file(true);
                }
            }
            FileEvent::Pace => {}
        }
        self.pump_file().await
    }

    pub(super) async fn pump_file(&mut self) -> Result<(), Error> {
        use crate::connection::dropped_file::FileKind;
        let Some(file) = self.file.as_mut() else {
            return Ok(());
        };
        if file.phase != Phase::Reading {
            return Ok(());
        }
        if let Some(local) = file.local.as_mut() {
            if file.credit
                && let Some(bytes) = file.block.take()
            {
                file.credit = file.last;
                if !bytes.is_empty() && local.data.try_send(bytes).is_err() {
                    self.finish_file(false);
                    return Ok(());
                }
                if !file.last {
                    if self.source.read_next(file.bundle, file.row).is_err() {
                        self.finish_file(true);
                    } else {
                        file.read_pending = true;
                    }
                }
            }
        } else if self.signals.remote {
            if Instant::now() >= file.deadline {
                self.cancel_file("deadline").await?;
                return Ok(());
            }
            if file.outstanding < 4 && Instant::now() >= file.next_chunk {
                if let Some(bytes) = file.block.take() {
                    if !bytes.is_empty() {
                        use base64::{Engine, engine::general_purpose::STANDARD};
                        let next = file.sent + bytes.len() as u64;
                        let params = serde_json::json!({"transfer_id": file.transfer, "offset": file.sent, "data": STANDARD.encode(bytes)});
                        let sent = self.connection.file_send(
                            file.bundle,
                            file.transfer,
                            FileKind::Chunk { next_offset: next },
                            params,
                        );
                        let result = tokio::time::timeout_at(file.deadline, sent).await;
                        if !matches!(&result, Ok(Ok(()))) {
                            file.reason = if result.is_err() {
                                "deadline"
                            } else {
                                "connection lost"
                            };
                            self.file_seal_pending = true;
                            self.finish_file(false);
                            return Err(connection::Error::Transport.into());
                        }
                        file.sent = next;
                        file.outstanding += 1;
                        file.next_chunk =
                            Instant::now() + Duration::from_nanos(1_000_000_000 / 112 + 1);
                    }
                    if !file.last {
                        if self.source.read_next(file.bundle, file.row).is_err() {
                            file.rows.push(ResultRow {
                                outcome: SaveOutcome::Failed(
                                    crate::connection::dropped_file::FailureReason::Changed,
                                ),
                                paste: PasteStatus::Unpasted,
                            });
                            self.finish_with_remote_cancel(true).await?;
                            return Ok(());
                        }
                        file.read_pending = true;
                    }
                }
            }
            if file.last
                && file.block.is_none()
                && !file.read_pending
                && file.outstanding == 0
                && file.sent == file.info[file.row].size
            {
                let params = serde_json::json!({"transfer_id": file.transfer});
                let sent =
                    self.connection
                        .file_send(file.bundle, file.transfer, FileKind::Commit, params);
                let result = tokio::time::timeout_at(file.deadline, sent).await;
                if !matches!(&result, Ok(Ok(()))) {
                    file.reason = if result.is_err() {
                        "deadline"
                    } else {
                        "connection lost"
                    };
                    self.file_seal_pending = true;
                    file.rows.push(ResultRow {
                        outcome: SaveOutcome::Unknown(
                            crate::connection::dropped_file::FailureReason::Transport,
                        ),
                        paste: PasteStatus::Unpasted,
                    });
                    self.finish_file(false);
                    return Err(connection::Error::Transport.into());
                }
                file.phase = Phase::Commit;
            }
        }
        Ok(())
    }
}

impl Viewer<'_> {
    pub(super) async fn file_replies(&mut self) -> Result<(), Error> {
        use crate::connection::dropped_file::{FailureReason, FileKind, saved_path};
        // The remote may report run_changed when its hold expires. Check our
        // absolute deadline before interpreting that response as revoked auth.
        if self
            .file
            .as_ref()
            .is_some_and(|f| f.phase != Phase::Done && Instant::now() >= f.deadline)
        {
            self.cancel_file("deadline").await?;
            return Ok(());
        }
        while let Some(reply) = self.connection.file_reply() {
            let Some(file) = self
                .file
                .as_mut()
                .filter(|f| f.bundle == reply.bundle && f.transfer == reply.transfer)
            else {
                continue;
            };
            if let Err(outcome) = &reply.outcome {
                let changed = matches!(
                    outcome,
                    SaveOutcome::Unknown(FailureReason::Changed)
                        | SaveOutcome::Failed(FailureReason::Changed)
                );
                let invalid = matches!(
                    outcome,
                    SaveOutcome::Unknown(FailureReason::Unauthorized | FailureReason::Changed)
                        | SaveOutcome::Failed(FailureReason::Unauthorized | FailureReason::Changed)
                );
                file.rows.push(ResultRow {
                    outcome: match outcome {
                        SaveOutcome::Failed(r) => SaveOutcome::Failed(*r),
                        SaveOutcome::Unknown(r) => SaveOutcome::Unknown(*r),
                        SaveOutcome::Saved(p) => SaveOutcome::Saved(p.clone()),
                    },
                    paste: PasteStatus::Unpasted,
                });
                if invalid {
                    file.reason = if changed {
                        "target changed"
                    } else {
                        "authorization expired"
                    };
                    self.file_seal_pending = true;
                    self.finish_with_remote_cancel(false).await?;
                    if let Some(input) = self.signals.input.as_mut() {
                        input.begin_switch();
                    }
                    return Err((if changed {
                        connection::Error::PaneUnavailable
                    } else {
                        connection::Error::Unauthorized
                    })
                    .into());
                }
                self.finish_with_remote_cancel(true).await?;
                continue;
            }
            match reply.kind {
                FileKind::Begin if file.phase == Phase::Begin => {
                    file.phase = Phase::Reading;
                }
                FileKind::Chunk { .. } if file.phase == Phase::Reading && file.outstanding > 0 => {
                    file.outstanding -= 1;
                }
                FileKind::Commit if file.phase == Phase::Commit => {
                    let result = reply.outcome.expect("checked reply");
                    let path = saved_path(result.to_string().as_bytes()).filter(|p| {
                        std::path::Path::new(p).file_name().and_then(|n| n.to_str())
                            == Some(file.info[file.row].name.as_str())
                    });
                    match path {
                        Some(path) => {
                            file.remote_started = false;
                            file.rows.push(ResultRow {
                                outcome: SaveOutcome::Saved(path),
                                paste: PasteStatus::Unpasted,
                            });
                            self.next_file_row().await;
                        }
                        None => {
                            file.rows.push(ResultRow {
                                outcome: SaveOutcome::Unknown(FailureReason::Reply),
                                paste: PasteStatus::Unpasted,
                            });
                            self.finish_with_remote_cancel(true).await?;
                        }
                    }
                }
                _ => {
                    self.finish_with_remote_cancel(false).await?;
                }
            }
        }
        self.pump_file().await
    }

    pub(super) async fn paste_saved_files(&mut self) -> Result<(), Error> {
        if !self.file.as_ref().is_some_and(|f| f.phase == Phase::Paste) {
            return Ok(());
        }
        while let Some(event) = self.connection.receive().now_or_never() {
            let event = event?;
            if self.queued.len() >= OVERLAY_QUEUED_EVENTS
                || self
                    .queued
                    .iter()
                    .map(TabEvent::wire_bytes)
                    .sum::<usize>()
                    .saturating_add(event.wire_bytes())
                    > OVERLAY_QUEUED_BYTES
            {
                return Err(connection::Error::Protocol.into());
            }
            self.queued.push_back(event);
        }
        let Some(file) = self.file.as_ref().filter(|f| f.phase == Phase::Paste) else {
            return Ok(());
        };
        if self
            .signals
            .input
            .as_ref()
            .is_some_and(|i| i.decoder.has_local_prefix())
            || self
                .terminal
                .pending_input()
                .map_err(|_| Error::TerminalIo)?
                != 0
        {
            return Ok(());
        }
        if Instant::now() >= file.deadline {
            if let Some(file) = self.file.as_mut() {
                file.reason = "deadline";
            }
            self.finish_file(false);
            return Ok(());
        }
        let Some(witness) = self
            .witness
            .as_ref()
            .filter(|w| same_target(file.owner, w.owner))
        else {
            return Ok(());
        };
        if !self.queued.is_empty()
            || !self.connection.is_settled()
            || self.panes.values().any(|p| p.projection.has_pending())
        {
            return Ok(());
        }
        let paths: Vec<_> = file
            .rows
            .iter()
            .take_while(|r| matches!(r.outcome, SaveOutcome::Saved(_)))
            .filter_map(|r| match &r.outcome {
                SaveOutcome::Saved(p) => Some(p.clone()),
                _ => None,
            })
            .collect();
        let (bytes, count) = paste_prefix(&paths, witness.modes.bracketed_paste);
        let target = file.owner.target;
        let file = self.file.as_mut().expect("file exists");
        file.sent_prefix = count;
        if count == 0 {
            self.finish_file(false);
            return Ok(());
        }
        file.phase = Phase::PasteAck;
        let deadline = file.deadline;
        match tokio::time::timeout_at(deadline, self.send_bytes(target, &bytes)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                self.file_input_ack(None);
                return Err(error);
            }
            Err(_) => {
                self.file_input_ack(None);
                return Err(Error::InputTimeout);
            }
        }
        if let Some(input) = self.signals.input.as_mut() {
            input.limit_reply_deadline(deadline);
        }
        Ok(())
    }

    pub(super) fn file_input_ack(&mut self, success: Option<bool>) {
        if let Some(file) = self.file.as_mut().filter(|f| f.phase == Phase::PasteAck) {
            file.record_ack(success);
            if success.is_none() {
                file.reason = if Instant::now() >= file.deadline {
                    "deadline"
                } else {
                    "connection lost"
                };
                self.file_seal_pending = true;
            }
        }
    }

    async fn finish_with_remote_cancel(&mut self, paste: bool) -> Result<(), Error> {
        use crate::connection::dropped_file::FileKind;
        let active = self.file.as_mut().and_then(|file| {
            if !file.remote_started {
                return None;
            }
            file.remote_started = false;
            Some((file.bundle, file.transfer))
        });
        if let Some((bundle, transfer)) = active {
            self.connection.file_retire(bundle);
            let params = serde_json::json!({"transfer_id": transfer});
            let result = tokio::time::timeout(
                Duration::from_secs(1),
                self.connection
                    .file_send(bundle, transfer, FileKind::Cancel, params),
            )
            .await;
            if !matches!(result, Ok(Ok(()))) {
                if let Some(file) = self.file.as_mut() {
                    if file.reason == "complete" {
                        file.reason = "connection lost";
                    }
                }
                self.file_seal_pending = true;
                self.finish_file(false);
                return Err(connection::Error::Transport.into());
            }
        }
        self.finish_file(paste);
        Ok(())
    }

    pub(super) async fn cancel_file(&mut self, reason: &'static str) -> Result<(), Error> {
        use crate::connection::dropped_file::FailureReason;
        let Some(file) = self.file.as_mut() else {
            return Ok(());
        };
        if file.phase == Phase::PasteAck || file.phase == Phase::Done {
            return Ok(());
        }
        file.reason = reason;
        if (file.local.is_some() || file.phase == Phase::Commit) && file.rows.len() == file.row {
            file.rows.push(ResultRow {
                outcome: SaveOutcome::Unknown(FailureReason::OutcomeUnknown),
                paste: PasteStatus::Unpasted,
            });
        }
        self.finish_with_remote_cancel(false).await
    }
    pub(super) fn file_waiting_ack(&self) -> bool {
        self.file
            .as_ref()
            .is_some_and(|f| f.phase == Phase::PasteAck)
    }
    pub(super) fn file_active(&self) -> bool {
        self.file.as_ref().is_some_and(|f| f.phase != Phase::Done)
    }
    pub(super) fn file_phase_returning(&self) -> bool {
        self.file
            .as_ref()
            .is_some_and(|f| f.phase == Phase::Returning)
    }
    pub(super) fn file_matches_painted(&self) -> bool {
        self.file.as_ref().is_some_and(|f| {
            self.witness
                .as_ref()
                .is_some_and(|w| same_target(f.owner, w.owner))
        })
    }
    pub(super) fn file_matches_owner(&self) -> bool {
        self.file.as_ref().is_none_or(|f| {
            if self.connection_epoch != f.owner.connection_epoch
                || self.signals.machine_realm != f.owner.realm
                || self.connection.selection.scope != f.owner.scope
                || self.active != Some(f.owner.target.pane_id)
            {
                return false;
            }
            self.owner()
                .map_or(self.signals.restore_by.is_some(), |owner| {
                    same_target(f.owner, owner)
                })
        })
    }
}

impl Transfer {
    fn record_ack(&mut self, success: Option<bool>) {
        for row in self.rows.iter_mut().take(self.sent_prefix) {
            row.paste = match success {
                Some(true) => PasteStatus::Pasted,
                Some(false) => PasteStatus::Unpasted,
                None => PasteStatus::Unknown,
            };
        }
        self.phase = Phase::Done;
    }
    pub(super) fn heading(&self) -> String {
        let saved = self
            .rows
            .iter()
            .filter(|r| matches!(r.outcome, SaveOutcome::Saved(_)))
            .count();
        match self.phase {
            Phase::Returning | Phase::Reserved | Phase::Recheck => {
                format!("Preparing {} files / Ctrl+B f: cancel", self.info.len())
            }
            Phase::Begin | Phase::Reading | Phase::Commit => format!(
                "Sending {}/{} (saved {}) / Ctrl+B f: cancel",
                self.row + 1,
                self.info.len(),
                saved
            ),
            Phase::Paste | Phase::PasteAck => {
                format!("File input pending (saved {}) / Ctrl+B f: cancel", saved)
            }
            Phase::Done => {
                let failed = self
                    .rows
                    .iter()
                    .filter(|r| matches!(r.outcome, SaveOutcome::Failed(_)))
                    .count();
                let unknown = self
                    .rows
                    .iter()
                    .filter(|r| {
                        matches!(r.outcome, SaveOutcome::Unknown(_))
                            || r.paste == PasteStatus::Unknown
                    })
                    .count();
                let unpasted = self
                    .rows
                    .iter()
                    .filter(|r| {
                        matches!(r.outcome, SaveOutcome::Saved(_))
                            && r.paste == PasteStatus::Unpasted
                    })
                    .count();
                format!(
                    "Files: {saved} saved, {failed} failed, {unknown} unknown, {unpasted} unpasted ({}) / Ctrl+B f then Ctrl+R",
                    self.reason
                )
            }
        }
    }
    fn result_frame(
        &self,
        size: crate::screen::Size,
        mode: CursorMode,
        selected: usize,
        horizontal: usize,
    ) -> String {
        render_results(&self.paths, &self.rows, size, mode, selected, horizontal)
    }
}

impl DisplayResult {
    pub(super) fn result_frame(
        &self,
        size: crate::screen::Size,
        mode: CursorMode,
        selected: usize,
        horizontal: usize,
    ) -> String {
        render_results(&self.paths, &self.rows, size, mode, selected, horizontal)
    }
}

fn render_results(
    paths: &[String],
    rows: &[ResultRow],
    size: crate::screen::Size,
    mode: CursorMode,
    selected: usize,
    horizontal: usize,
) -> String {
    let mut frame = clear_and_heading(size, "File results / Esc: back", mode);
    let capacity = size.rows.saturating_sub(2);
    let first = selected.saturating_add(1).saturating_sub(capacity);
    for (i, path) in paths.iter().enumerate().skip(first).take(capacity) {
        let status = match rows.get(i) {
            Some(ResultRow {
                outcome: SaveOutcome::Saved(_),
                paste: PasteStatus::Pasted,
            }) => "saved, pasted",
            Some(ResultRow {
                outcome: SaveOutcome::Saved(_),
                paste: PasteStatus::Unknown,
            }) => "saved, input unknown",
            Some(ResultRow {
                outcome: SaveOutcome::Saved(_),
                ..
            }) => "saved, unpasted",
            Some(ResultRow {
                outcome: SaveOutcome::Failed(_),
                ..
            }) => "failed",
            Some(ResultRow {
                outcome: SaveOutcome::Unknown(_),
                ..
            }) => "save unknown",
            None => "not sent",
        };
        let detail = match rows.get(i) {
            Some(ResultRow {
                outcome: SaveOutcome::Saved(saved),
                ..
            }) => format!("{path} -> {saved}"),
            Some(ResultRow {
                outcome: SaveOutcome::Failed(reason) | SaveOutcome::Unknown(reason),
                ..
            }) => format!("{path} ({reason:?})"),
            None => path.clone(),
        };
        let visible: String = detail
            .chars()
            .skip(if i == selected { horizontal } else { 0 })
            .collect();
        crate::screen::pane_text(
            &mut frame,
            crate::tab_layout::Area {
                column: 0,
                row: i - first + 1,
                width: size.columns,
                height: 1,
            },
            &format!(
                "{} {}: {}",
                if i == selected { ">" } else { " " },
                status,
                visible
            ),
        );
    }
    frame
}
