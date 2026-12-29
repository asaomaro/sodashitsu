//! Own only the outer Linux terminal and restore the modes that the viewer changes.
use crate::{
    graphics::{GraphicsBudget, GraphicsMode},
    input::{Action, Decoder},
    screen::{CursorMode, Size},
};
use rustix::{
    fs::{Mode, OFlags, fstat, open},
    process::getpgrp,
    termios::{OptionalActions, Termios, tcgetattr, tcgetpgrp, tcgetwinsize, tcsetattr, ttyname},
};
use sodashitsu_protocol::pane_invocation::Target;
use sodashitsu_pty::ReadyFd;
use std::{
    io::{self, IsTerminal},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Copy)]
pub(crate) enum ImageScope {
    Pane(Target),
    Screen,
}

struct OwnedImages {
    confirmed: Vec<(Option<Target>, Vec<u32>)>,
    possible: Vec<u32>,
    sixel: bool,
    pending: bool,
    possible_sixel: bool,
}

#[derive(Default)]
struct ResizeProbe {
    enabled: bool,
    failed: bool,
    generation: u64,
    pending: Option<(u64, Size, Instant)>,
    scanner: ProbeScanner,
    decoder: Decoder,
    needs_query: bool,
}

pub(crate) struct ImageFrame {
    scope: ImageScope,
    ids: Vec<u32>,
    sixel: bool,
}

impl Default for OwnedImages {
    fn default() -> Self {
        Self {
            confirmed: Vec::new(),
            possible: Vec::new(),
            sixel: false,
            pending: false,
            possible_sixel: false,
        }
    }
}

fn delete_ids(output: &mut String, ids: &[u32]) {
    use std::fmt::Write;
    for id in ids {
        let _ = write!(output, "\x1b_Ga=d,d=I,i={id},q=2\x1b\\");
    }
}
use tokio::time::{Instant, timeout, timeout_at};

const MODE_QUERY_BYTES: &[u8] = b"\x1b[?25$p\x1b[?1049$p";
const INPUT_MODE_QUERY_BYTES: &[u8] = b"\x1b[?25$p\x1b[?1049$p\x1b[?2004$p";
const MODE_QUERY_TIME: Duration = Duration::from_millis(200);
const WRITE_TIME: Duration = Duration::from_millis(2200);
const RESTORE_TIME: Duration = Duration::from_millis(250);
const KITTY_PROBE_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";
const ALTERNATE: &[u8] = b"\x1b[22;0t\x1b[?1049h\x1b[?1004h";
const ALTERNATE_AND_PASTE: &[u8] = b"\x1b[22;0t\x1b[?1049h\x1b[?2004h\x1b[?1004h";

pub(crate) struct Terminal {
    fd: ReadyFd,
    original: Termios,
    raw: bool,
    alternate: bool,
    paste_owned: bool,
    cursor_visible: Option<bool>,
    image_mode: Mutex<GraphicsMode>,
    images: Mutex<OwnedImages>,
    view_decoder: Mutex<Decoder>,
    budget: Arc<GraphicsBudget>,
    resize_probe: Mutex<ResizeProbe>,
    writer: Arc<tokio::sync::Mutex<()>>,
    image_repaint: AtomicBool,
    osc_dirty: Arc<AtomicBool>,
    mouse_restore: Vec<u8>,
    mouse_enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Osc52Outcome {
    Sent,
    NotSent,
    Unknown,
}

pub(crate) enum Entered {
    Quit,
    AlreadyAlternate,
    AlternateUnavailable,
    PasteUnavailable,
    Viewer(CursorMode),
}

impl Terminal {
    #[cfg(test)]
    pub(crate) fn test_terminal(fd: std::os::fd::OwnedFd) -> io::Result<Self> {
        rustix::fs::fcntl_setfl(&fd, OFlags::NONBLOCK)?;
        let original = tcgetattr(&fd)?;
        Ok(Self {
            fd: ReadyFd::new(fd)?,
            original,
            raw: false,
            alternate: false,
            paste_owned: false,
            cursor_visible: None,
            image_mode: Mutex::new(GraphicsMode::Kitty),
            images: Mutex::new(OwnedImages::default()),
            view_decoder: Mutex::new(Decoder::default()),
            budget: Arc::new(GraphicsBudget::new()),
            resize_probe: Mutex::new(ResizeProbe::default()),
            writer: Arc::new(tokio::sync::Mutex::new(())),
            image_repaint: AtomicBool::new(false),
            osc_dirty: Arc::new(AtomicBool::new(false)),
            mouse_restore: Vec::new(),
            mouse_enabled: false,
        })
    }
    pub(crate) fn graphics_budget(&self) -> Arc<GraphicsBudget> {
        self.budget.clone()
    }
    pub(crate) fn image_repaint_needed(&self) -> bool {
        self.image_repaint.load(Ordering::Acquire)
    }
    pub(crate) fn consume_image_repaint(&self) {
        self.image_repaint.store(false, Ordering::Release);
    }
    pub(crate) fn image_mode(&self) -> GraphicsMode {
        let mut resize = self.resize_probe.lock().unwrap();
        if resize
            .pending
            .is_some_and(|(_, _, deadline)| Instant::now() >= deadline)
        {
            resize.pending = None;
            resize.failed = true;
            *self.image_mode.lock().unwrap() = GraphicsMode::Markers;
        }
        if self.real_size().ok().flatten().is_none() {
            return if matches!(*self.image_mode.lock().unwrap(), GraphicsMode::Text) {
                GraphicsMode::Text
            } else {
                GraphicsMode::Markers
            };
        }
        *self.image_mode.lock().unwrap()
    }

    pub(crate) fn has_sixel(&self) -> bool {
        self.images.lock().unwrap().sixel
    }

    pub(crate) fn has_images(&self) -> bool {
        let images = self.images.lock().unwrap();
        images.sixel || images.possible_sixel || !images.confirmed.is_empty() || images.pending
    }

    pub(crate) fn free_kitty_ids(&self, scope: ImageScope) -> Vec<u32> {
        let images = self.images.lock().unwrap();
        let retained = images
            .confirmed
            .iter()
            .filter(|(owner, _)| match scope {
                ImageScope::Screen => false,
                ImageScope::Pane(target) => *owner != Some(target),
            })
            .map(|(_, ids)| ids.len())
            .sum::<usize>();
        (2..=1537)
            .filter(|id| {
                !images.possible.contains(id)
                    && !images.confirmed.iter().any(|(_, ids)| ids.contains(id))
            })
            .take(512usize.saturating_sub(retained))
            .collect()
    }

    pub(crate) fn begin_frame(
        &self,
        scope: ImageScope,
        ids: Vec<u32>,
        sixel: bool,
    ) -> io::Result<(String, ImageFrame)> {
        let mut images = self.images.lock().unwrap();
        if images.pending
            || ids.len() > 512
            || ids
                .iter()
                .enumerate()
                .any(|(index, id)| ids[..index].contains(id))
            || images.possible.len() + ids.len() > 1024
            || ids.iter().any(|id| {
                *id < 2
                    || images.possible.contains(id)
                    || images.confirmed.iter().any(|(_, owned)| owned.contains(id))
            })
        {
            return Err(io::Error::other("image frame ownership unavailable"));
        }
        let mut old = Vec::new();
        for (target, owned) in &images.confirmed {
            if matches!(scope, ImageScope::Screen)
                || matches!(scope, ImageScope::Pane(pane) if Some(pane) == *target)
            {
                old.extend_from_slice(owned);
            }
        }
        let retained = images
            .confirmed
            .iter()
            .map(|(_, owned)| owned.len())
            .sum::<usize>()
            - old.len();
        if retained + ids.len() > 512 || images.possible.len() + old.len() + ids.len() > 1024 {
            return Err(io::Error::other("image recovery limit exceeded"));
        }
        images.possible.extend_from_slice(&old);
        images.possible.extend_from_slice(&ids);
        images.pending = true;
        images.possible_sixel |= sixel;
        let mut prefix = String::new();
        delete_ids(&mut prefix, &old);
        if images.sixel || sixel {
            prefix.push_str("\x1b[2J");
        }
        Ok((prefix, ImageFrame { scope, ids, sixel }))
    }

    pub(crate) fn finish_frame(&self, frame: ImageFrame, owners: Vec<(Target, Vec<u32>)>) {
        let mut images = self.images.lock().unwrap();
        images.confirmed.retain(|(owner, _)| match frame.scope {
            ImageScope::Screen => false,
            ImageScope::Pane(pane) => *owner != Some(pane),
        });
        debug_assert_eq!(
            frame.ids.len(),
            owners.iter().map(|(_, ids)| ids.len()).sum::<usize>()
        );
        for (target, ids) in owners {
            if !ids.is_empty() {
                images.confirmed.push((Some(target), ids));
            }
        }
        images.possible.clear();
        images.sixel = frame.sixel;
        images.pending = false;
        images.possible_sixel = false;
    }

    pub(crate) fn abort_frame(&self, _frame: ImageFrame) {
        // The possible IDs remain owned until cleanup succeeds or restore runs.
    }

    pub(crate) async fn cleanup_images(&self) -> io::Result<()> {
        let sequence = {
            let images = self.images.lock().unwrap();
            let mut sequence = String::from("\x18\x1b\\");
            for (_, ids) in &images.confirmed {
                delete_ids(&mut sequence, ids);
            }
            delete_ids(&mut sequence, &images.possible);
            if images.sixel || images.possible_sixel {
                sequence.push_str("\x1b[2J");
            }
            sequence
        };
        timeout(RESTORE_TIME, async {
            let _writer = self.writer.lock().await;
            self.write_all(sequence.as_bytes()).await
        })
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
        *self.images.lock().unwrap() = OwnedImages::default();
        self.flush_resize_query()?;
        Ok(())
    }

    pub(crate) fn open() -> io::Result<Self> {
        let stdin = io::stdin();
        let stdout = io::stdout();
        if !stdin.is_terminal() || !stdout.is_terminal() {
            return Err(io::Error::other("a terminal is required"));
        }
        let identity = |file: rustix::fs::Stat| (file.st_dev, file.st_ino, file.st_rdev);
        let input_device = identity(fstat(&stdin)?);
        let path = ttyname(&stdin, Vec::new())?;
        let fd = open(
            path.as_c_str(),
            OFlags::RDWR | OFlags::NONBLOCK | OFlags::CLOEXEC | OFlags::NOCTTY,
            Mode::empty(),
        )?;
        if identity(fstat(&stdout)?) != input_device
            || identity(fstat(&fd)?) != input_device
            || tcgetpgrp(&fd)? != getpgrp()
        {
            return Err(io::Error::other("a foreground terminal is required"));
        }
        let original = tcgetattr(&fd)?;
        Ok(Self {
            fd: ReadyFd::new(fd)?,
            original,
            raw: false,
            alternate: false,
            paste_owned: false,
            cursor_visible: None,
            image_mode: Mutex::new(GraphicsMode::Text),
            images: Mutex::new(OwnedImages::default()),
            view_decoder: Mutex::new(Decoder::default()),
            budget: Arc::new(GraphicsBudget::new()),
            resize_probe: Mutex::new(ResizeProbe::default()),
            writer: Arc::new(tokio::sync::Mutex::new(())),
            image_repaint: AtomicBool::new(false),
            osc_dirty: Arc::new(AtomicBool::new(false)),
            mouse_restore: Vec::new(),
            mouse_enabled: false,
        })
    }

    pub(crate) async fn enter(
        &mut self,
        prefixed: &mut bool,
        mut decoder: Option<&mut Decoder>,
        workspace_mouse: bool,
    ) -> io::Result<Entered> {
        let mut raw = self.original.clone();
        raw.make_raw();
        tcsetattr(self.fd.get_ref(), OptionalActions::Now, &raw)?;
        self.raw = true;
        let interactive = decoder.is_some();
        let Some(modes) = self.query_modes(prefixed, decoder.as_deref_mut()).await? else {
            return Ok(Entered::Quit);
        };
        match modes.alternate {
            Some(ModeState::Set | ModeState::PermanentlySet) => {
                return Ok(Entered::AlreadyAlternate);
            }
            Some(ModeState::PermanentlyReset) => return Ok(Entered::AlternateUnavailable),
            _ => {}
        }
        if interactive && modes.paste == Some(ModeState::PermanentlyReset) {
            return Ok(Entered::PasteUnavailable);
        }
        self.cursor_visible = match modes.cursor {
            Some(ModeState::Set) => Some(true),
            Some(ModeState::Reset) => Some(false),
            _ => None,
        };
        // A completed portion of a write already belongs to this viewer.
        self.alternate = true;
        self.paste_owned = interactive
            && !matches!(
                modes.paste,
                Some(ModeState::Set | ModeState::PermanentlySet)
            );
        self.write(if self.paste_owned {
            ALTERNATE_AND_PASTE
        } else {
            ALTERNATE
        })
        .await?;
        if modes.alternate == Some(ModeState::Reset) {
            if !self.probe_images(prefixed, decoder.as_deref_mut()).await? {
                return Ok(Entered::Quit);
            }
        } else if std::env::var("SODA_TUI_IMAGES")
            .ok()
            .is_none_or(|v| v.is_empty() || v == "auto" || v == "halfblock")
        {
            *self.image_mode.lock().unwrap() = GraphicsMode::HalfBlock;
        }
        if workspace_mouse && let Some(input) = decoder.as_deref_mut() {
            if !self.acquire_mouse(input).await? {
                return Ok(Entered::Quit);
            }
        }
        Ok(Entered::Viewer(if self.cursor_visible.is_some() {
            CursorMode::Terminal
        } else {
            CursorMode::Cell
        }))
    }

    pub(crate) fn mouse_enabled(&self) -> bool {
        self.mouse_enabled
    }

    async fn query_mouse(
        &self,
        decoder: &mut Decoder,
    ) -> io::Result<Option<[Option<ModeState>; 9]>> {
        let mut query = String::new();
        use std::fmt::Write;
        for id in MOUSE_MODES {
            let _ = write!(query, "\x1b[?{id}$p");
        }
        let deadline = Instant::now() + MODE_QUERY_TIME;
        timeout_at(deadline, self.write_all(query.as_bytes()))
            .await
            .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
        let mut scanner = MouseReplies::default();
        let mut values = [None; 9];
        let mut seen = [false; 9];
        let mut conflict = [false; 9];
        let mut bytes = [0; 128];
        loop {
            let Ok(read) = timeout_at(deadline, self.read_input(&mut bytes)).await else {
                for index in 0..values.len() {
                    if conflict[index] {
                        values[index] = None;
                    }
                }
                return Ok(Some(values));
            };
            let read = read?;
            for &byte in &bytes[..read] {
                let pasting = decoder.pasting();
                if decoder
                    .feed(&[byte], false, Instant::now())
                    .contains(&Action::Quit)
                {
                    return Ok(None);
                }
                if !pasting && !decoder.pasting() {
                    if let Some((index, state)) = scanner.push(byte) {
                        if seen[index] && values[index] != Some(state) {
                            conflict[index] = true;
                        }
                        if !seen[index] {
                            values[index] = Some(state);
                            seen[index] = true;
                        }
                    }
                }
            }
            if seen.iter().all(|seen| *seen) {
                for index in 0..values.len() {
                    if conflict[index] {
                        values[index] = None;
                    }
                }
                return Ok(Some(values));
            }
        }
    }

    async fn acquire_mouse(&mut self, decoder: &mut Decoder) -> io::Result<bool> {
        let Some(initial) = self.query_mouse(decoder).await? else {
            return Ok(false);
        };
        // Unknown states and unsupported desired modes are never changed.
        if initial.iter().any(Option::is_none) {
            return Ok(true);
        }
        let states = initial.map(Option::unwrap);
        let desired_tracking = if matches!(
            states[4],
            ModeState::Set | ModeState::Reset | ModeState::PermanentlySet
        ) {
            4
        } else if matches!(
            states[3],
            ModeState::Set | ModeState::Reset | ModeState::PermanentlySet
        ) {
            3
        } else {
            return Ok(true);
        };
        if !matches!(
            states[6],
            ModeState::Set | ModeState::Reset | ModeState::PermanentlySet
        ) {
            return Ok(true);
        }
        for (range, desired) in [(0..5, desired_tracking), (5..9, 6)] {
            if range
                .clone()
                .any(|i| i != desired && states[i] == ModeState::PermanentlySet)
            {
                return Ok(true);
            }
            if range
                .clone()
                .filter(|&i| matches!(states[i], ModeState::Set | ModeState::PermanentlySet))
                .count()
                > 1
            {
                return Ok(true);
            }
        }
        let mut restore = String::new();
        let mut change = String::new();
        use std::fmt::Write;
        for (range, desired) in [(0..5, desired_tracking), (5..9, 6)] {
            if matches!(states[desired], ModeState::Set | ModeState::PermanentlySet) {
                continue;
            }
            for i in range.clone() {
                if matches!(states[i], ModeState::Set | ModeState::Reset) {
                    let _ = write!(restore, "\x1b[?{}l", MOUSE_MODES[i]);
                }
            }
            for i in range {
                if states[i] == ModeState::Set {
                    let _ = write!(restore, "\x1b[?{}h", MOUSE_MODES[i]);
                }
            }
            let _ = write!(change, "\x1b[?{}h", MOUSE_MODES[desired]);
        }
        self.mouse_restore = restore.into_bytes(); // before the first possibly partial write
        if !change.is_empty() {
            timeout(WRITE_TIME, self.write_all(change.as_bytes()))
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
        }
        let Some(verified) = self.query_mouse(decoder).await? else {
            return Ok(false);
        };
        let valid = [(0..5, desired_tracking), (5..9, 6)]
            .into_iter()
            .all(|(range, desired)| {
                range.into_iter().all(|i| {
                    let Some(state) = verified[i] else {
                        return false;
                    };
                    let set = matches!(state, ModeState::Set | ModeState::PermanentlySet);
                    set == (i == desired)
                })
            });
        if !valid {
            if !self.mouse_restore.is_empty() {
                timeout(RESTORE_TIME, self.write_all(&self.mouse_restore))
                    .await
                    .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
                let Some(restored) = self.query_mouse(decoder).await? else {
                    return Ok(false);
                };
                if restored != initial {
                    return Err(io::Error::other("mouse mode rollback failed"));
                }
                self.mouse_restore.clear();
            }
            return Ok(true);
        }
        self.mouse_enabled = true;
        Ok(true)
    }

    pub(crate) fn size(&self) -> io::Result<Size> {
        let size = tcgetwinsize(self.fd.get_ref())?;
        Ok(if size.ws_col != 0 && size.ws_row != 0 {
            Size {
                columns: usize::from(size.ws_col),
                rows: usize::from(size.ws_row),
            }
        } else {
            Size {
                columns: 80,
                rows: 24,
            }
        })
    }

    fn real_size(&self) -> io::Result<Option<Size>> {
        let size = tcgetwinsize(self.fd.get_ref())?;
        Ok((size.ws_col != 0 && size.ws_row != 0).then_some(Size {
            columns: usize::from(size.ws_col),
            rows: usize::from(size.ws_row),
        }))
    }

    async fn probe_images(
        &self,
        prefixed: &mut bool,
        mut decoder: Option<&mut Decoder>,
    ) -> io::Result<bool> {
        let interactive = decoder.is_some();
        let setting = std::env::var("SODA_TUI_IMAGES").unwrap_or_default();
        if setting == "off" {
            return Ok(true);
        }
        if setting == "halfblock" {
            *self.image_mode.lock().unwrap() = GraphicsMode::HalfBlock;
            return Ok(true);
        }
        let Some(kind) = image_candidate() else {
            if setting.is_empty() || setting == "auto" {
                *self.image_mode.lock().unwrap() = GraphicsMode::HalfBlock;
            }
            return Ok(true);
        };
        let Some(size) = self.real_size()? else {
            return Ok(true);
        };
        let query = match kind {
            ProbeKind::Kitty => format!("\x1b_Ga=q,i=1,f=100,t=d,q=0;{KITTY_PROBE_PNG}\x1b\\"),
            ProbeKind::Sixel => String::from("\x1b[c\x1b[?1070$p\x1b[?80$p\x1b[?8452$p\x1b[16t"),
        };
        let deadline = Instant::now() + MODE_QUERY_TIME;
        match timeout_at(deadline, self.write_all(query.as_bytes())).await {
            Err(_) => {
                timeout(RESTORE_TIME, self.write_all(b"\x18\x1b\\"))
                    .await
                    .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
                return Ok(true);
            }
            Ok(result) => result?,
        }
        let mut scan = ProbeScanner::default();
        let mut result = ProbeResult::default();
        let mut bytes = [0; 256];
        loop {
            let length = match timeout_at(deadline, self.read_input(&mut bytes)).await {
                Err(_) => break,
                Ok(length) => length?,
            };
            for &byte in &bytes[..length] {
                let mut view_decoder = self.view_decoder.lock().unwrap();
                let input = decoder.as_deref_mut().unwrap_or(&mut view_decoder);
                let pasting = input.pasting();
                if input
                    .feed(&[byte], false, Instant::now())
                    .contains(&Action::Quit)
                {
                    return Ok(false);
                }
                if !interactive {
                    *prefixed = input.has_local_prefix();
                }
                if pasting || input.pasting() {
                    scan.clear();
                    continue;
                }
                if let Some(reply) = scan.push(byte) {
                    result.accept(&reply);
                }
            }
            if let Some(mode) = result.mode(kind, size) {
                if self.real_size()?.is_none_or(|current| {
                    current.columns != size.columns || current.rows != size.rows
                }) {
                    break;
                }
                *self.image_mode.lock().unwrap() = mode;
                if matches!(mode, GraphicsMode::Sixel { .. }) {
                    self.resize_probe.lock().unwrap().enabled = true;
                }
                break;
            }
        }
        if matches!(*self.image_mode.lock().unwrap(), GraphicsMode::Text)
            && (setting.is_empty() || setting == "auto" || setting == "sixel")
        {
            *self.image_mode.lock().unwrap() = GraphicsMode::HalfBlock;
        }
        Ok(true)
    }

    async fn query_modes(
        &self,
        prefixed: &mut bool,
        mut decoder: Option<&mut Decoder>,
    ) -> io::Result<Option<Modes>> {
        let interactive = decoder.is_some();
        let query = if interactive {
            INPUT_MODE_QUERY_BYTES
        } else {
            MODE_QUERY_BYTES
        };
        timeout(MODE_QUERY_TIME, self.write_all(query))
            .await
            .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
        let deadline = Instant::now() + MODE_QUERY_TIME;
        let mut scan = ModeReply::default();
        let mut modes = Modes::default();
        let mut bytes = [0; 128];
        loop {
            let Ok(length) = timeout_at(deadline, self.read_input(&mut bytes)).await else {
                return Ok(Some(modes));
            };
            let length = length?;
            let now = Instant::now();
            for &byte in &bytes[..length] {
                let mut view_decoder = self.view_decoder.lock().unwrap();
                let input = decoder.as_deref_mut().unwrap_or(&mut view_decoder);
                let pasted = input.pasting();
                if input.feed(&[byte], false, now).contains(&Action::Quit) {
                    return Ok(None);
                }
                if !interactive {
                    *prefixed = input.has_local_prefix();
                }
                if pasted || input.pasting() {
                    continue;
                }
                let (_, reply) = scan.push(byte);
                match reply {
                    Some(Reply::Cursor(value)) => {
                        modes.cursor.get_or_insert(value);
                    }
                    Some(Reply::Alternate(value)) => {
                        modes.alternate.get_or_insert(value);
                    }
                    Some(Reply::Paste(value)) => {
                        modes.paste.get_or_insert(value);
                    }
                    None => {}
                }
            }
            if modes.cursor.is_some()
                && modes.alternate.is_some()
                && (!interactive || modes.paste.is_some())
            {
                return Ok(Some(modes));
            }
            tokio::task::yield_now().await;
        }
    }

    pub(crate) async fn read_view_input(&self, prefixed: &mut bool) -> io::Result<bool> {
        let mut input = [0; 256];
        let read = self.read_input(&mut input).await?;
        let mut decoder = self.view_decoder.lock().unwrap();
        let actions = decoder.feed(&input[..read], false, Instant::now());
        *prefixed = decoder.has_local_prefix();
        Ok(actions.contains(&Action::Quit))
    }

    pub(crate) async fn resized(&self) -> io::Result<()> {
        let should_query = {
            let mut resize = self.resize_probe.lock().unwrap();
            if !resize.enabled || resize.failed {
                return Ok(());
            }
            resize.generation = resize.generation.wrapping_add(1);
            *self.image_mode.lock().unwrap() = GraphicsMode::Markers;
            resize.pending.is_none()
        };
        if should_query {
            self.start_resize_query()?;
        }
        Ok(())
    }

    fn start_resize_query(&self) -> io::Result<()> {
        let Ok(_writer) = self.writer.try_lock() else {
            self.resize_probe.lock().unwrap().needs_query = true;
            return Ok(());
        };
        let Some(size) = self.real_size()? else {
            return Ok(());
        };
        let deadline = Instant::now() + MODE_QUERY_TIME;
        {
            let mut resize = self.resize_probe.lock().unwrap();
            if !resize.enabled || resize.failed || resize.pending.is_some() {
                return Ok(());
            }
            resize.needs_query = false;
            resize.pending = Some((resize.generation, size, deadline));
        }
        match rustix::io::write(self.fd.get_ref(), b"\x1b[16t") {
            Ok(5) => Ok(()),
            Ok(written) => {
                if written != 0 && rustix::io::write(self.fd.get_ref(), b"\x18").ok() != Some(1) {
                    return Err(io::Error::other(
                        "could not cancel a partial terminal query",
                    ));
                }
                let mut resize = self.resize_probe.lock().unwrap();
                resize.pending = None;
                resize.failed = true;
                Ok(())
            }
            Err(error) if error == rustix::io::Errno::AGAIN || error == rustix::io::Errno::INTR => {
                let mut resize = self.resize_probe.lock().unwrap();
                resize.pending = None;
                resize.failed = true;
                Ok(())
            }
            Err(error) => Err(error.into()),
        }
    }

    fn accept_resize_replies(&self, bytes: &[u8]) -> io::Result<()> {
        let mut retry = false;
        {
            let mut resize = self.resize_probe.lock().unwrap();
            for &byte in bytes {
                let pasting = resize.decoder.pasting();
                resize.decoder.feed(&[byte], false, Instant::now());
                if pasting || resize.decoder.pasting() {
                    resize.scanner.clear();
                    continue;
                }
                if !resize.enabled || resize.failed || resize.pending.is_none() {
                    resize.scanner.clear();
                    continue;
                }
                let Some(reply) = resize.scanner.push(byte) else {
                    continue;
                };
                let mut parsed = ProbeResult::default();
                parsed.accept(&reply);
                let Some((cell_width, cell_height)) = parsed.cell else {
                    continue;
                };
                let Some((generation, size, deadline)) = resize.pending.take() else {
                    continue;
                };
                if Instant::now() >= deadline {
                    resize.failed = true;
                    continue;
                }
                let now = self.real_size()?;
                if generation != resize.generation
                    || now.is_none_or(|now| now.columns != size.columns || now.rows != size.rows)
                {
                    retry = true;
                } else {
                    *self.image_mode.lock().unwrap() = GraphicsMode::Sixel {
                        cell_width,
                        cell_height,
                        columns: size.columns,
                        rows: size.rows,
                    };
                    self.image_repaint.store(true, Ordering::Release);
                }
            }
        }
        if retry {
            self.start_resize_query()?;
        }
        Ok(())
    }

    pub(crate) async fn read_input(&self, bytes: &mut [u8]) -> io::Result<usize> {
        let length = read(&self.fd, bytes).await?;
        if length == 0 {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        }
        self.accept_resize_replies(&bytes[..length])?;
        Ok(length)
    }

    pub(crate) fn pending_input(&self) -> io::Result<usize> {
        usize::try_from(rustix::io::ioctl_fionread(self.fd.get_ref())?)
            .map_err(|_| io::Error::other("terminal input count is out of range"))
    }

    pub(crate) async fn write(&self, data: &[u8]) -> io::Result<()> {
        let result = timeout(WRITE_TIME, async {
            let _writer = self.writer.lock().await;
            self.write_all(data).await
        })
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?;
        result?;
        let needs_query = self.resize_probe.lock().unwrap().needs_query;
        if needs_query {
            self.start_resize_query()?;
        }
        Ok(())
    }

    pub(crate) async fn frame_writer(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.writer.lock().await
    }

    pub(crate) async fn write_frame_part(
        &self,
        _guard: &tokio::sync::MutexGuard<'_, ()>,
        data: &[u8],
    ) -> io::Result<()> {
        timeout(WRITE_TIME, self.write_all(data))
            .await
            .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
    }

    pub(crate) fn flush_resize_query(&self) -> io::Result<()> {
        let needed = self.resize_probe.lock().unwrap().needs_query;
        if needed {
            self.start_resize_query()?;
        }
        Ok(())
    }

    async fn write_all(&self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            let mut ready = self.fd.writable().await?;
            match ready.try_io(|fd| rustix::io::write(fd.get_ref(), data).map_err(Into::into)) {
                Err(_) => {}
                Ok(Err(error)) if error.kind() == io::ErrorKind::Interrupted => {}
                Ok(Err(error)) => return Err(error),
                Ok(Ok(0)) => return Err(io::Error::from(io::ErrorKind::WriteZero)),
                Ok(Ok(written)) => data = &data[written..],
            }
        }
        Ok(())
    }

    pub(crate) async fn copy_writer(&self) -> tokio::sync::OwnedMutexGuard<()> {
        self.writer.clone().lock_owned().await
    }

    /// Acceptance transfers the writer and duplicate descriptor to a bounded task.
    /// Dropping the caller cannot cancel an accepted write or cause a retry.
    pub(crate) async fn send_osc52(
        &self,
        guard: tokio::sync::OwnedMutexGuard<()>,
        text: &str,
    ) -> io::Result<Osc52Outcome> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let data = format!("\x1b]52;c;{}\x1b\\", STANDARD.encode(text));
        let fd = ReadyFd::new(rustix::io::dup(self.fd.get_ref())?)?;
        let dirty = self.osc_dirty.clone();
        let task = tokio::spawn(async move {
            let _guard = guard;
            let mut written = 0usize;
            dirty.store(true, Ordering::Release);
            let _result = timeout(RESTORE_TIME, async {
                while written < data.len() {
                    let mut ready = fd.writable().await?;
                    match ready.try_io(|fd| {
                        rustix::io::write(fd.get_ref(), &data.as_bytes()[written..])
                            .map_err(io::Error::from)
                    }) {
                        Err(_) => {}
                        Ok(Err(error)) if error.kind() == io::ErrorKind::Interrupted => {}
                        Ok(Err(error)) => return Err(error),
                        Ok(Ok(0)) => return Err(io::Error::from(io::ErrorKind::WriteZero)),
                        Ok(Ok(count)) => written += count,
                    }
                }
                Ok::<(), io::Error>(())
            })
            .await;
            if written == data.len() {
                dirty.store(false, Ordering::Release);
                return Ok(Osc52Outcome::Sent);
            }
            if written == 0 {
                dirty.store(false, Ordering::Release);
                return Ok(Osc52Outcome::NotSent);
            }
            let reset = timeout(RESTORE_TIME, write_fd(&fd, b"\x18\x1b\\")).await;
            if !matches!(reset, Ok(Ok(()))) {
                return Err(io::Error::other("failed to restore partial OSC 52"));
            }
            dirty.store(false, Ordering::Release);
            Ok(Osc52Outcome::Unknown)
        });
        task.await
            .map_err(|_| io::Error::other("OSC 52 writer task failed"))?
    }

    pub(crate) async fn restore(&mut self) -> io::Result<()> {
        // A copy accepted by a caller that was later cancelled still owns this
        // writer until its bounded send and recovery have both finished.
        let writer = self.writer.clone();
        let guard = timeout(RESTORE_TIME * 3, writer.lock_owned()).await;
        let Ok(_guard) = guard else {
            let _ = self.restore_attributes();
            return Err(io::Error::from(io::ErrorKind::TimedOut));
        };
        let screen = if self.alternate {
            let result = timeout(RESTORE_TIME, self.write_all(&self.restore_sequence()))
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))
                .and_then(|result| result);
            if result.is_ok() {
                self.alternate = false;
                self.paste_owned = false;
                self.mouse_restore.clear();
                self.mouse_enabled = false;
            }
            result
        } else {
            Ok(())
        };
        let attributes = self.restore_attributes();
        screen.and(attributes)
    }

    fn restore_sequence(&self) -> Vec<u8> {
        let mut output = Vec::with_capacity(32);
        let images = self.images.lock().unwrap();
        if self.osc_dirty.load(Ordering::Acquire) {
            output.extend_from_slice(b"\x18\x1b\\");
        }
        if images.pending || images.sixel || !images.confirmed.is_empty() {
            let mut cleanup = String::from("\x18\x1b\\");
            for (_, ids) in &images.confirmed {
                delete_ids(&mut cleanup, ids);
            }
            delete_ids(&mut cleanup, &images.possible);
            if images.sixel || images.possible_sixel {
                cleanup.push_str("\x1b[2J");
            }
            output.extend_from_slice(cleanup.as_bytes());
        }
        output.extend_from_slice(&self.mouse_restore);
        if self.paste_owned {
            output.extend_from_slice(b"\x1b[?2004l");
        }
        output.extend_from_slice(b"\x1b[?1004l\x1b[?2026l\x1b[0 q\x1b[0m\x1b[?1049l\x1b[23;0t");
        if let Some(visible) = self.cursor_visible {
            output.extend_from_slice(if visible { b"\x1b[?25h" } else { b"\x1b[?25l" });
        }
        output
    }

    fn restore_attributes(&mut self) -> io::Result<()> {
        if self.raw {
            tcsetattr(self.fd.get_ref(), OptionalActions::Now, &self.original)?;
            self.raw = false;
        }
        Ok(())
    }
}

async fn write_fd(fd: &ReadyFd, mut data: &[u8]) -> io::Result<()> {
    while !data.is_empty() {
        let mut ready = fd.writable().await?;
        match ready.try_io(|fd| rustix::io::write(fd.get_ref(), data).map_err(io::Error::from)) {
            Err(_) => {}
            Ok(Err(error)) if error.kind() == io::ErrorKind::Interrupted => {}
            Ok(Err(error)) => return Err(error),
            Ok(Ok(0)) => return Err(io::Error::from(io::ErrorKind::WriteZero)),
            Ok(Ok(written)) => data = &data[written..],
        }
    }
    Ok(())
}

async fn read(fd: &ReadyFd, bytes: &mut [u8]) -> io::Result<usize> {
    loop {
        let mut ready = fd.readable().await?;
        match ready.try_io(|fd| rustix::io::read(fd.get_ref(), &mut *bytes).map_err(Into::into)) {
            Err(_) => {}
            Ok(Err(error)) if error.kind() == io::ErrorKind::Interrupted => {}
            Ok(result) => return result,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProbeKind {
    Kitty,
    Sixel,
}

fn image_candidate() -> Option<ProbeKind> {
    let setting = match std::env::var_os("SODA_TUI_IMAGES") {
        Some(value) => value.into_string().ok()?,
        None => String::new(),
    };
    let term = std::env::var("TERM").ok()?;
    let multiplexed = ["TMUX", "STY"]
        .iter()
        .any(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty()));
    candidate(&setting, &term, multiplexed)
}

fn candidate(setting: &str, term: &str, multiplexed: bool) -> Option<ProbeKind> {
    if multiplexed {
        return None;
    }
    match (setting, term) {
        ("" | "auto", "xterm-kitty") => Some(ProbeKind::Kitty),
        ("sixel", "xterm" | "xterm-256color") => Some(ProbeKind::Sixel),
        _ => None,
    }
}

#[derive(Default)]
struct ProbeScanner {
    bytes: Vec<u8>,
}
impl ProbeScanner {
    fn clear(&mut self) {
        self.bytes.clear();
    }
    fn push(&mut self, byte: u8) -> Option<Vec<u8>> {
        if self.bytes.is_empty() {
            if byte == 0x1b {
                self.bytes.push(byte);
            }
            return None;
        }
        if self.bytes.len() == 1 && !matches!(byte, b'[' | b'_') {
            self.clear();
            if byte == 0x1b {
                self.bytes.push(byte);
            }
            return None;
        }
        self.bytes.push(byte);
        if self.bytes.len() > 256 {
            self.clear();
            return None;
        }
        let complete = if self.bytes[1] == b'[' {
            self.bytes.len() > 2 && (0x40..=0x7e).contains(&byte)
        } else {
            self.bytes.ends_with(b"\x1b\\")
        };
        complete.then(|| std::mem::take(&mut self.bytes))
    }
}

#[derive(Default)]
struct ProbeResult {
    kitty: bool,
    da: bool,
    private: bool,
    scrolling: bool,
    geometry: bool,
    cell: Option<(usize, usize)>,
}
impl ProbeResult {
    fn accept(&mut self, reply: &[u8]) {
        if let Some(body) = reply
            .strip_prefix(b"\x1b_G")
            .and_then(|v| v.strip_suffix(b"\x1b\\"))
        {
            if let Some(index) = body.iter().position(|b| *b == b';') {
                let (attrs, status) = (&body[..index], &body[index + 1..]);
                self.kitty |= status == b"OK" && attrs == b"i=1";
            }
        }
        let Some(body) = reply.strip_prefix(b"\x1b[") else {
            return;
        };
        if let Some(da) = body.strip_prefix(b"?").and_then(|v| v.strip_suffix(b"c")) {
            let fields: Vec<_> = da.split(|b| *b == b';').collect();
            self.da |= fields
                .first()
                .is_some_and(|field| *field == b"1" || *field == b"63")
                && fields
                    .iter()
                    .all(|f| !f.is_empty() && f.iter().all(u8::is_ascii_digit))
                && fields.iter().skip(1).any(|field| *field == b"4");
        }
        self.private |= matches!(body, b"?1070;1$y" | b"?1070;3$y");
        self.scrolling |= matches!(body, b"?80;2$y" | b"?80;4$y");
        self.geometry |= matches!(body, b"?8452;2$y" | b"?8452;4$y");
        if let Some(fields) = body.strip_prefix(b"6;").and_then(|v| v.strip_suffix(b"t")) {
            if let Some(index) = fields.iter().position(|b| *b == b';') {
                let (height, width) = (&fields[..index], &fields[index + 1..]);
                let number = |v: &[u8]| {
                    if v.is_empty() || !v.iter().all(u8::is_ascii_digit) {
                        return None;
                    }
                    std::str::from_utf8(v)
                        .ok()?
                        .parse::<usize>()
                        .ok()
                        .filter(|v| *v > 0)
                };
                self.cell = number(height).zip(number(width)).map(|(h, w)| (w, h));
            }
        }
    }
    fn mode(&self, kind: ProbeKind, size: Size) -> Option<GraphicsMode> {
        match kind {
            ProbeKind::Kitty if self.kitty => Some(GraphicsMode::Kitty),
            ProbeKind::Sixel if self.da && self.private && self.scrolling && self.geometry => {
                let (cell_width, cell_height) = self.cell?;
                Some(GraphicsMode::Sixel {
                    cell_width,
                    cell_height,
                    columns: size.columns,
                    rows: size.rows,
                })
            }
            _ => None,
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // If an accepted copy outlives its caller, restore behind the same
        // writer.  In particular, do not restore and then emit a late OSC.
        if self.writer.try_lock().is_err()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
            && let Ok(fd) = rustix::io::dup(self.fd.get_ref())
            && let Ok(fd) = ReadyFd::new(fd)
        {
            let writer = self.writer.clone();
            let mut sequence = b"\x18\x1b\\".to_vec();
            if self.alternate {
                sequence.extend_from_slice(&self.restore_sequence());
            }
            let raw = self.raw;
            let original = self.original.clone();
            runtime.spawn(async move {
                let _guard = writer.lock_owned().await;
                if !sequence.is_empty() {
                    let _ = timeout(RESTORE_TIME, write_fd(&fd, &sequence)).await;
                }
                if raw {
                    let _ = tcsetattr(fd.get_ref(), OptionalActions::Now, &original);
                }
            });
            self.raw = false;
            self.alternate = false;
            return;
        }
        if self.alternate {
            let _ = rustix::io::write(self.fd.get_ref(), &self.restore_sequence());
        }
        let _ = self.restore_attributes();
    }
}

const MOUSE_MODES: [u16; 9] = [9, 1000, 1001, 1002, 1003, 1005, 1006, 1015, 1016];

#[derive(Default)]
struct MouseReplies {
    bytes: Vec<u8>,
}
impl MouseReplies {
    fn push(&mut self, byte: u8) -> Option<(usize, ModeState)> {
        if byte == 0x1b {
            self.bytes.clear();
        }
        if self.bytes.len() >= 32 {
            self.bytes.clear();
            return None;
        }
        self.bytes.push(byte);
        if byte != b'y' {
            return None;
        }
        let bytes = std::mem::take(&mut self.bytes);
        let body = bytes.strip_prefix(b"\x1b[?")?.strip_suffix(b"$y")?;
        let sep = body.iter().position(|b| *b == b';')?;
        let id = std::str::from_utf8(&body[..sep])
            .ok()?
            .parse::<u16>()
            .ok()?;
        let state = match &body[sep + 1..] {
            b"0" => ModeState::Unsupported,
            b"1" => ModeState::Set,
            b"2" => ModeState::Reset,
            b"3" => ModeState::PermanentlySet,
            b"4" => ModeState::PermanentlyReset,
            _ => return None,
        };
        Some((MOUSE_MODES.iter().position(|mode| *mode == id)?, state))
    }
}

#[derive(Default)]
struct Modes {
    cursor: Option<ModeState>,
    alternate: Option<ModeState>,
    paste: Option<ModeState>,
}

#[derive(Default)]
struct ModeReply {
    matched: [usize; 3],
    values: [u8; 3],
}

#[derive(Debug, PartialEq, Eq)]
enum Reply {
    Cursor(ModeState),
    Alternate(ModeState),
    Paste(ModeState),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModeState {
    Unsupported,
    Set,
    Reset,
    PermanentlySet,
    PermanentlyReset,
}

impl ModeReply {
    fn push(&mut self, byte: u8) -> (bool, Option<Reply>) {
        let mut part_of_reply = false;
        let patterns = [
            b"\x1b[?25;#$y".as_slice(),
            b"\x1b[?1049;#$y".as_slice(),
            b"\x1b[?2004;#$y".as_slice(),
        ];
        for (index, (offset, reply)) in self.matched.iter_mut().zip(patterns).enumerate() {
            let advanced = if reply[*offset] == b'#' {
                self.values[index] = byte;
                matches!(byte, b'0'..=b'4')
            } else {
                byte == reply[*offset]
            };
            part_of_reply |= advanced || byte == reply[0];
            *offset = if advanced {
                *offset + 1
            } else {
                usize::from(byte == reply[0])
            };
            if *offset == reply.len() {
                let value = match self.values[index] {
                    b'1' => ModeState::Set,
                    b'2' => ModeState::Reset,
                    b'3' => ModeState::PermanentlySet,
                    b'4' => ModeState::PermanentlyReset,
                    _ => ModeState::Unsupported,
                };
                self.matched = [0; 3];
                return (
                    true,
                    Some(match index {
                        0 => Reply::Cursor(value),
                        1 => Reply::Alternate(value),
                        _ => Reply::Paste(value),
                    }),
                );
            }
        }
        (part_of_reply, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn contradictory_mouse_replies_fall_back_or_roll_back() {
        for conflict_round in [0, 1] {
            let pair = rustix_openpty::openpty(None, None).unwrap();
            rustix::fs::fcntl_setfl(&pair.controller, OFlags::NONBLOCK).unwrap();
            let mut raw = tcgetattr(&pair.user).unwrap();
            raw.make_raw();
            tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
            let mut terminal = Terminal::test_terminal(pair.user).unwrap();
            let controller = ReadyFd::new(pair.controller).unwrap();
            let fixture = async {
                let mut rollback = Vec::new();
                let rounds = if conflict_round == 0 { 1 } else { 3 };
                for round in 0..rounds {
                    let mut received = Vec::new();
                    while received.windows(2).filter(|w| *w == b"$p").count() < MOUSE_MODES.len() {
                        let mut bytes = [0; 1024];
                        let n = read(&controller, &mut bytes).await.unwrap();
                        received.extend_from_slice(&bytes[..n]);
                    }
                    if round == 2 {
                        rollback = received;
                    }
                    let mut response = String::new();
                    use std::fmt::Write;
                    for mode in MOUSE_MODES {
                        let set = if round == 1 {
                            matches!(mode, 1003 | 1006)
                        } else {
                            matches!(mode, 1002 | 1016)
                        };
                        let state = if set { 1 } else { 2 };
                        let _ = write!(response, "\x1b[?{mode};{state}$y");
                        if round == conflict_round && mode == 1003 {
                            let _ = write!(response, "\x1b[?{mode};{}$y", if set { 2 } else { 1 });
                        }
                    }
                    write_fd(&controller, response.as_bytes()).await.unwrap();
                }
                rollback
            };
            let mut decoder = Decoder::default();
            let (result, rollback) = tokio::join!(terminal.acquire_mouse(&mut decoder), fixture);
            assert!(result.unwrap());
            assert!(!terminal.mouse_enabled());
            assert!(terminal.mouse_restore.is_empty());
            if conflict_round == 1 {
                assert!(
                    rollback
                        .windows(b"\x1b[?1002h".len())
                        .any(|w| w == b"\x1b[?1002h")
                );
            }
        }
    }

    #[tokio::test]
    async fn mouse_interrupted_setting_keeps_restoration_ledger() {
        use rustix::termios::{Action, tcflow};
        let pair = rustix_openpty::openpty(None, None).unwrap();
        rustix::fs::fcntl_setfl(&pair.controller, OFlags::NONBLOCK).unwrap();
        let mut raw = tcgetattr(&pair.user).unwrap();
        raw.make_raw();
        tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
        let flow_fd = rustix::io::dup(&pair.user).unwrap();
        let mut terminal = Terminal::test_terminal(pair.user).unwrap();
        terminal.alternate = true;
        let controller = ReadyFd::new(pair.controller).unwrap();
        let fixture = async {
            let mut received = Vec::new();
            while received.windows(2).filter(|w| *w == b"$p").count() < MOUSE_MODES.len() {
                let mut bytes = [0; 1024];
                let n = read(&controller, &mut bytes).await.unwrap();
                received.extend_from_slice(&bytes[..n]);
            }
            let mut response = String::new();
            use std::fmt::Write;
            for mode in MOUSE_MODES {
                let state = if matches!(mode, 1002 | 1016) { 1 } else { 2 };
                let _ = write!(response, "\x1b[?{mode};{state}$y");
            }
            write_fd(&controller, response.as_bytes()).await.unwrap();
            tcflow(&flow_fd, Action::OOff).unwrap();
        };
        let mut decoder = Decoder::default();
        let (result, ()) = tokio::join!(
            timeout(
                Duration::from_millis(100),
                terminal.acquire_mouse(&mut decoder)
            ),
            fixture
        );
        assert!(result.is_err());
        assert!(!terminal.mouse_restore.is_empty());
        assert!(!terminal.mouse_enabled());
        tcflow(&flow_fd, Action::OOn).unwrap();
        terminal.restore().await.unwrap();
        assert!(terminal.mouse_restore.is_empty());
    }

    #[tokio::test]
    async fn mouse_unanswered_queries_do_not_start_a_lease() {
        let pair = rustix_openpty::openpty(None, None).unwrap();
        let mut terminal = Terminal::test_terminal(pair.user).unwrap();
        let mut decoder = Decoder::default();
        assert!(terminal.acquire_mouse(&mut decoder).await.unwrap());
        assert!(!terminal.mouse_enabled());
        assert!(terminal.mouse_restore.is_empty());
    }

    #[tokio::test]
    async fn mouse_mismatched_verification_rolls_back_and_checks_previous_modes() {
        let pair = rustix_openpty::openpty(None, None).unwrap();
        rustix::fs::fcntl_setfl(&pair.controller, OFlags::NONBLOCK).unwrap();
        let mut raw = tcgetattr(&pair.user).unwrap();
        raw.make_raw();
        tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
        let mut terminal = Terminal::test_terminal(pair.user).unwrap();
        let controller = ReadyFd::new(pair.controller).unwrap();
        let fixture = async {
            let mut rollback = Vec::new();
            for round in 0..3 {
                let mut received = Vec::new();
                while received.windows(2).filter(|w| *w == b"$p").count() < MOUSE_MODES.len() {
                    let mut bytes = [0; 1024];
                    let n = read(&controller, &mut bytes).await.unwrap();
                    received.extend_from_slice(&bytes[..n]);
                }
                if round == 2 {
                    rollback = received;
                }
                let mut response = String::new();
                use std::fmt::Write;
                for mode in MOUSE_MODES {
                    let state = if mode == 1001 {
                        0
                    } else if matches!(mode, 1002 | 1016) {
                        1
                    } else {
                        2
                    };
                    let _ = write!(response, "\x1b[?{mode};{state}$y");
                }
                write_fd(&controller, response.as_bytes()).await.unwrap();
            }
            rollback
        };
        let mut decoder = Decoder::default();
        let (result, rollback) = tokio::join!(terminal.acquire_mouse(&mut decoder), fixture);
        assert!(result.unwrap());
        assert!(!terminal.mouse_enabled());
        assert!(terminal.mouse_restore.is_empty());
        assert!(
            rollback
                .windows(b"\x1b[?1002h".len())
                .any(|w| w == b"\x1b[?1002h")
        );
        assert!(
            rollback
                .windows(b"\x1b[?1016h".len())
                .any(|w| w == b"\x1b[?1016h")
        );
    }

    #[tokio::test]
    async fn mouse_permanent_conflict_never_changes_the_terminal() {
        let pair = rustix_openpty::openpty(None, None).unwrap();
        rustix::fs::fcntl_setfl(&pair.controller, OFlags::NONBLOCK).unwrap();
        let mut raw = tcgetattr(&pair.user).unwrap();
        raw.make_raw();
        tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
        let mut terminal = Terminal::test_terminal(pair.user).unwrap();
        let controller = ReadyFd::new(pair.controller).unwrap();
        let fixture = async {
            let mut received = Vec::new();
            while received.windows(2).filter(|w| *w == b"$p").count() < MOUSE_MODES.len() {
                let mut bytes = [0; 1024];
                let n = read(&controller, &mut bytes).await.unwrap();
                received.extend_from_slice(&bytes[..n]);
            }
            let mut response = String::new();
            use std::fmt::Write;
            for mode in MOUSE_MODES {
                let _ = write!(
                    response,
                    "\x1b[?{mode};{}$y",
                    if mode == 1000 { 3 } else { 2 }
                );
            }
            write_fd(&controller, response.as_bytes()).await.unwrap();
        };
        let mut decoder = Decoder::default();
        let (result, ()) = tokio::join!(terminal.acquire_mouse(&mut decoder), fixture);
        assert!(result.unwrap());
        assert!(!terminal.mouse_enabled());
        assert!(terminal.mouse_restore.is_empty());
    }

    #[tokio::test]
    async fn mouse_lease_restores_exclusive_tracking_and_encoding() {
        let pair = rustix_openpty::openpty(None, None).unwrap();
        rustix::fs::fcntl_setfl(&pair.controller, OFlags::NONBLOCK).unwrap();
        let mut raw = tcgetattr(&pair.user).unwrap();
        raw.make_raw();
        tcsetattr(&pair.user, OptionalActions::Now, &raw).unwrap();
        let mut terminal = Terminal::test_terminal(pair.user).unwrap();
        terminal.alternate = true;
        let controller = ReadyFd::new(pair.controller).unwrap();
        let fixture = async {
            let mut commands = Vec::new();
            for round in 0..2 {
                let mut received = Vec::new();
                while received.windows(2).filter(|w| *w == b"$p").count() < MOUSE_MODES.len() {
                    let mut bytes = [0; 1024];
                    let n = read(&controller, &mut bytes).await.unwrap();
                    received.extend_from_slice(&bytes[..n]);
                }
                if round == 1 {
                    commands.extend_from_slice(&received);
                }
                let mut response = String::new();
                use std::fmt::Write;
                for mode in MOUSE_MODES {
                    let set = if round == 0 {
                        matches!(mode, 1002 | 1016)
                    } else {
                        matches!(mode, 1003 | 1006)
                    };
                    let state = if mode == 1001 {
                        0
                    } else if set {
                        1
                    } else {
                        2
                    };
                    let _ = write!(response, "\x1b[?{mode};{state}$y");
                }
                write_fd(&controller, response.as_bytes()).await.unwrap();
            }
            commands
        };
        let mut decoder = Decoder::default();
        let (result, commands) = tokio::join!(terminal.acquire_mouse(&mut decoder), fixture);
        assert!(result.unwrap());
        assert!(terminal.mouse_enabled());
        assert!(
            commands
                .windows(b"\x1b[?1003h".len())
                .any(|w| w == b"\x1b[?1003h")
        );
        assert!(
            commands
                .windows(b"\x1b[?1006h".len())
                .any(|w| w == b"\x1b[?1006h")
        );
        assert!(
            terminal
                .mouse_restore
                .windows(b"\x1b[?1002h".len())
                .any(|w| w == b"\x1b[?1002h")
        );
        assert!(
            terminal
                .mouse_restore
                .windows(b"\x1b[?1016h".len())
                .any(|w| w == b"\x1b[?1016h")
        );
        assert!(
            !terminal
                .mouse_restore
                .windows(b"\x1b[?1001l".len())
                .any(|w| w == b"\x1b[?1001l")
        );
        terminal.restore().await.unwrap();
    }

    #[tokio::test]
    async fn osc_zero_byte_write_is_not_sent() {
        use rustix::termios::{Action, tcflow};
        let pair = rustix_openpty::openpty(None, None).unwrap();
        let terminal = Terminal::test_terminal(pair.user).unwrap();
        tcflow(terminal.fd.get_ref(), Action::OOff).unwrap();
        let guard = terminal.copy_writer().await;
        assert_eq!(
            terminal.send_osc52(guard, "copy").await.unwrap(),
            Osc52Outcome::NotSent
        );
        assert!(!terminal.osc_dirty.load(Ordering::Acquire));
        tcflow(terminal.fd.get_ref(), Action::OOn).unwrap();
    }

    #[tokio::test]
    async fn osc_partial_write_is_unknown_and_terminates_the_string() {
        let pair = rustix_openpty::openpty(None, None).unwrap();
        rustix::fs::fcntl_setfl(&pair.controller, OFlags::NONBLOCK).unwrap();
        let terminal = Terminal::test_terminal(pair.user).unwrap();
        let controller = ReadyFd::new(pair.controller).unwrap();
        let payload = "x".repeat(64 * 1024);
        let guard = terminal.copy_writer().await;
        let drain = async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            let mut output = Vec::new();
            timeout(Duration::from_secs(1), async {
                while !output.windows(3).any(|w| w == b"\x18\x1b\\") {
                    let mut bytes = [0; 4096];
                    let n = read(&controller, &mut bytes).await.unwrap();
                    output.extend_from_slice(&bytes[..n]);
                }
            })
            .await
            .unwrap();
            output
        };
        let (result, output) = tokio::join!(terminal.send_osc52(guard, &payload), drain);
        assert_eq!(result.unwrap(), Osc52Outcome::Unknown);
        assert!(output.starts_with(b"\x1b]52;c;"));
        assert!(!terminal.osc_dirty.load(Ordering::Acquire));
    }

    #[tokio::test]
    async fn osc_copy_survives_caller_cancellation_before_restore() {
        use rustix::termios::{Action, tcflow};
        let pair = rustix_openpty::openpty(None, None).unwrap();
        rustix::fs::fcntl_setfl(&pair.controller, OFlags::NONBLOCK).unwrap();
        let mut terminal = Terminal::test_terminal(pair.user).unwrap();
        terminal.alternate = true;
        tcflow(terminal.fd.get_ref(), Action::OOff).unwrap();
        let terminal = Arc::new(terminal);
        let guard = terminal.copy_writer().await;
        let task_terminal = terminal.clone();
        let caller = tokio::spawn(async move { task_terminal.send_osc52(guard, "sample").await });
        timeout(Duration::from_secs(1), async {
            while !terminal.osc_dirty.load(Ordering::Acquire) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        caller.abort();
        let _ = caller.await;
        tcflow(terminal.fd.get_ref(), Action::OOn).unwrap();
        let mut terminal = Arc::try_unwrap(terminal).ok().unwrap();
        terminal.restore().await.unwrap();
        let controller = ReadyFd::new(pair.controller).unwrap();
        let mut output = Vec::new();
        timeout(Duration::from_secs(1), async {
            while !output
                .windows(b"\x1b[?1049l".len())
                .any(|w| w == b"\x1b[?1049l")
            {
                let mut bytes = [0; 1024];
                let count = read(&controller, &mut bytes).await.unwrap();
                output.extend_from_slice(&bytes[..count]);
            }
        })
        .await
        .unwrap();
        let osc = output
            .windows(b"\x1b]52;c;c2FtcGxl\x1b\\".len())
            .position(|w| w == b"\x1b]52;c;c2FtcGxl\x1b\\")
            .unwrap();
        let restore = output
            .windows(b"\x1b[?1049l".len())
            .position(|w| w == b"\x1b[?1049l")
            .unwrap();
        assert!(osc < restore);
        assert!(!terminal.osc_dirty.load(Ordering::Acquire));
    }

    #[test]
    fn mouse_replies_keep_unsupported_and_permanent_states_distinct() {
        let mut scanner = MouseReplies::default();
        let mut replies = Vec::new();
        for &byte in b"\x1b[?1003;3$y\x1b[?1006;0$y\x1b[?1016;2$y" {
            if let Some(reply) = scanner.push(byte) {
                replies.push(reply);
            }
        }
        assert_eq!(
            replies,
            vec![
                (4, ModeState::PermanentlySet),
                (6, ModeState::Unsupported),
                (8, ModeState::Reset)
            ]
        );
    }

    #[test]
    fn image_candidates_require_explicit_sixel_and_no_multiplexer() {
        for (setting, term, expected) in [
            ("", "xterm-kitty", Some(ProbeKind::Kitty)),
            ("auto", "xterm-kitty", Some(ProbeKind::Kitty)),
            ("sixel", "xterm", Some(ProbeKind::Sixel)),
            ("sixel", "xterm-256color", Some(ProbeKind::Sixel)),
            ("", "xterm", None),
            ("auto", "xterm-256color", None),
            ("sixel", "xterm-kitty", None),
            ("off", "xterm-kitty", None),
            ("off", "xterm", None),
            ("unknown", "xterm-kitty", None),
            ("unknown", "xterm", None),
            ("auto", "screen", None),
            ("sixel", "screen-256color", None),
            ("auto", "tmux-256color", None),
            ("sixel", "tmux", None),
            ("auto", "unknown", None),
            ("sixel", "unknown", None),
        ] {
            assert_eq!(
                candidate(setting, term, false),
                expected,
                "{setting:?}, {term:?}"
            );
            assert_eq!(
                candidate(setting, term, true),
                None,
                "{setting:?}, {term:?}"
            );
        }
    }

    #[test]
    fn capability_evidence_is_bounded_and_exact() {
        let mut scanner = ProbeScanner::default();
        let mut parsed = ProbeResult::default();
        for chunk in [b"\x1b_Gi=".as_slice(), b"1;O", b"K\x1b", b"\\"] {
            for &byte in chunk {
                if let Some(reply) = scanner.push(byte) {
                    parsed.accept(&reply);
                }
            }
        }
        let size = Size {
            columns: 80,
            rows: 24,
        };
        assert!(
            ProbeResult::default()
                .mode(ProbeKind::Kitty, size)
                .is_none()
        );
        assert!(
            ProbeResult::default()
                .mode(ProbeKind::Sixel, size)
                .is_none()
        );
        assert!(matches!(
            parsed.mode(ProbeKind::Kitty, size),
            Some(GraphicsMode::Kitty)
        ));
        for invalid in [
            b"\x1b_Gi=1,i=2;OK\x1b\\".as_slice(),
            b"\x1b_Gi=1;ERROR\x1b\\",
        ] {
            let mut parsed = ProbeResult::default();
            parsed.accept(invalid);
            assert!(parsed.mode(ProbeKind::Kitty, size).is_none());
        }
        let mut parsed = ProbeResult::default();
        for reply in [
            b"\x1b[?63;1;2;4;6c".as_slice(),
            b"\x1b[?1070;1$y",
            b"\x1b[?80;2$y",
            b"\x1b[?8452;2$y",
            b"\x1b[6;17;9t",
        ] {
            parsed.accept(reply);
        }
        assert!(matches!(
            parsed.mode(ProbeKind::Sixel, size),
            Some(GraphicsMode::Sixel {
                cell_width: 9,
                cell_height: 17,
                ..
            })
        ));
        let mut malformed = ProbeResult::default();
        malformed.accept(b"\x1b[6;+17;9t");
        malformed.accept(b"\x1b[?4c");
        assert!(malformed.cell.is_none() && !malformed.da);
        for &byte in b"\x1b_G".iter().chain(std::iter::repeat(&b'x').take(300)) {
            scanner.push(byte);
        }
        assert!(scanner.bytes.len() <= 256);
    }

    #[test]
    fn kitty_probe_is_a_decodable_png() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let data = STANDARD.decode(KITTY_PROBE_PNG).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(data))
            .read_info()
            .unwrap();
        let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut buffer).unwrap();
        assert_eq!((frame.width, frame.height), (1, 1));
        reader.finish().unwrap();
    }

    #[tokio::test]
    async fn aborted_frame_ledger_retains_only_targeted_cleanup() {
        let pair = rustix_openpty::openpty(None, None).unwrap();
        let mut terminal = Terminal::test_terminal(pair.user).unwrap();
        terminal.alternate = true;
        let target = Target {
            pane_id: uuid::Uuid::from_u128(1),
            run_id: uuid::Uuid::from_u128(2),
        };
        let (_, frame) = terminal
            .begin_frame(ImageScope::Pane(target), vec![2], false)
            .unwrap();
        terminal.finish_frame(frame, vec![(target, vec![2])]);
        let (prefix, frame) = terminal
            .begin_frame(ImageScope::Pane(target), vec![3], true)
            .unwrap();
        assert!(prefix.contains("a=d,d=I,i=2"));
        terminal.abort_frame(frame);
        assert!(
            terminal
                .begin_frame(ImageScope::Screen, vec![], false)
                .is_err()
        );
        let restore = String::from_utf8(terminal.restore_sequence()).unwrap();
        assert!(restore.contains("a=d,d=I,i=2") && restore.contains("a=d,d=I,i=3"));
        assert!(restore.contains("\x1b[2J"));
        assert!(!restore.contains("a=d,d=A"));
    }

    #[tokio::test]
    async fn pane_image_candidates_respect_other_panes_ownership() {
        let pair = rustix_openpty::openpty(None, None).unwrap();
        let terminal = Terminal::test_terminal(pair.user).unwrap();
        let first = Target {
            pane_id: uuid::Uuid::from_u128(1),
            run_id: uuid::Uuid::from_u128(2),
        };
        let second = Target {
            pane_id: uuid::Uuid::from_u128(3),
            run_id: uuid::Uuid::from_u128(4),
        };
        let ids: Vec<_> = (2..506).collect();
        let (_, frame) = terminal
            .begin_frame(ImageScope::Screen, ids.clone(), false)
            .unwrap();
        terminal.finish_frame(frame, vec![(first, ids)]);
        let free = terminal.free_kitty_ids(ImageScope::Pane(second));
        assert_eq!(free.len(), 8);
        let (_, frame) = terminal
            .begin_frame(ImageScope::Pane(second), free.clone(), false)
            .unwrap();
        terminal.finish_frame(frame, vec![(second, free)]);
        assert!(
            terminal
                .free_kitty_ids(ImageScope::Pane(Target {
                    pane_id: uuid::Uuid::from_u128(5),
                    run_id: uuid::Uuid::from_u128(6)
                }))
                .is_empty()
        );
    }

    #[tokio::test]
    async fn resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final() {
        use rustix::termios::{Winsize, tcsetwinsize};
        let pair = rustix_openpty::openpty(None, None).unwrap();
        let terminal = Terminal::test_terminal(pair.user).unwrap();
        let grid = |columns, rows| Winsize {
            ws_col: columns,
            ws_row: rows,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        tcsetwinsize(terminal.fd.get_ref(), grid(80, 24)).unwrap();
        terminal.resize_probe.lock().unwrap().enabled = true;
        terminal.resized().await.unwrap();
        tcsetwinsize(terminal.fd.get_ref(), grid(90, 30)).unwrap();
        terminal.resized().await.unwrap();
        tcsetwinsize(terminal.fd.get_ref(), grid(80, 24)).unwrap();
        terminal.resized().await.unwrap();
        terminal.accept_resize_replies(b"\x1b[6;11;7t").unwrap();
        assert!(matches!(terminal.image_mode(), GraphicsMode::Markers));
        terminal.accept_resize_replies(b"\x1b[6;17;9t").unwrap();
        assert!(matches!(
            terminal.image_mode(),
            GraphicsMode::Sixel {
                cell_width: 9,
                cell_height: 17,
                ..
            }
        ));
        assert!(terminal.image_repaint_needed());
        terminal.resized().await.unwrap();
        terminal
            .resize_probe
            .lock()
            .unwrap()
            .pending
            .as_mut()
            .unwrap()
            .2 = Instant::now() - Duration::from_millis(1);
        terminal.accept_resize_replies(b"\x1b[6;17;9t").unwrap();
        assert!(terminal.resize_probe.lock().unwrap().failed);
        terminal.resized().await.unwrap();
        assert!(matches!(terminal.image_mode(), GraphicsMode::Markers));
        assert!(terminal.resize_probe.lock().unwrap().pending.is_none());
    }

    #[tokio::test]
    async fn resize_reports_inside_a_paste_started_before_capability_are_ignored() {
        use rustix::termios::{Winsize, tcsetwinsize};
        let pair = rustix_openpty::openpty(None, None).unwrap();
        let terminal = Terminal::test_terminal(pair.user).unwrap();
        tcsetwinsize(
            terminal.fd.get_ref(),
            Winsize {
                ws_col: 80,
                ws_row: 24,
                ws_xpixel: 0,
                ws_ypixel: 0,
            },
        )
        .unwrap();
        terminal.accept_resize_replies(b"\x1b[200~").unwrap();
        terminal.resize_probe.lock().unwrap().enabled = true;
        terminal.resized().await.unwrap();
        terminal.accept_resize_replies(b"\x1b[6;17;9t").unwrap();
        assert!(terminal.resize_probe.lock().unwrap().pending.is_some());
        terminal
            .accept_resize_replies(b"\x1b[201~\x1b[6;17;9t")
            .unwrap();
        assert!(matches!(terminal.image_mode(), GraphicsMode::Sixel { .. }));
    }

    #[tokio::test]
    async fn restores_the_actual_tty_after_a_blocked_draw() {
        use rustix::{
            fs::fcntl_setfl,
            termios::{Action, tcflow},
        };
        let pair = rustix_openpty::openpty(None, None).unwrap();
        fcntl_setfl(&pair.controller, OFlags::NONBLOCK).unwrap();
        fcntl_setfl(&pair.user, OFlags::NONBLOCK).unwrap();
        let original = tcgetattr(&pair.user).unwrap();
        let mut terminal = Terminal {
            fd: ReadyFd::new(pair.user).unwrap(),
            original,
            raw: false,
            alternate: false,
            paste_owned: false,
            cursor_visible: None,
            image_mode: Mutex::new(GraphicsMode::Text),
            images: Mutex::new(OwnedImages::default()),
            view_decoder: Mutex::new(Decoder::default()),
            budget: Arc::new(GraphicsBudget::new()),
            resize_probe: Mutex::new(ResizeProbe::default()),
            writer: Arc::new(tokio::sync::Mutex::new(())),
            image_repaint: AtomicBool::new(false),
            osc_dirty: Arc::new(AtomicBool::new(false)),
            mouse_restore: Vec::new(),
            mouse_enabled: false,
        };
        assert!(matches!(
            terminal.enter(&mut false, None, false).await.unwrap(),
            Entered::Viewer(CursorMode::Cell)
        ));
        tcflow(terminal.fd.get_ref(), Action::OOff).unwrap();
        let problem = terminal
            .write(b"draw while output is stopped")
            .await
            .unwrap_err();
        assert_eq!(problem.kind(), io::ErrorKind::TimedOut);
        tcflow(terminal.fd.get_ref(), Action::OOn).unwrap();

        terminal.restore().await.unwrap();
        let after = tcgetattr(terminal.fd.get_ref()).unwrap();
        assert_eq!(after.input_modes, terminal.original.input_modes);
        assert_eq!(after.output_modes, terminal.original.output_modes);
        assert_eq!(after.control_modes, terminal.original.control_modes);
        assert_eq!(after.local_modes, terminal.original.local_modes);
        let controller = ReadyFd::new(pair.controller).unwrap();
        let output = timeout(Duration::from_secs(1), async {
            let mut output = Vec::new();
            let restore = b"\x1b[?1049l";
            while !output.windows(restore.len()).any(|chunk| chunk == restore) {
                let mut bytes = [0; 1024];
                let length = read(&controller, &mut bytes).await.unwrap();
                assert!(length > 0);
                output.extend_from_slice(&bytes[..length]);
            }
            output
        })
        .await
        .expect("restoration was written to the PTY");
        assert!(
            output
                .windows(ALTERNATE.len())
                .any(|chunk| chunk == ALTERNATE)
        );
    }

    #[test]
    fn an_incomplete_cursor_reply_does_not_consume_the_quit_prefix() {
        let mut decoder = Decoder::default();
        let now = Instant::now();
        assert!(decoder.feed(b"\x1b[?25;", false, now).is_empty());
        assert!(decoder.feed(b"\x02q", false, now).contains(&Action::Quit));
    }

    #[test]
    fn mode_queries_ignore_partial_and_unrelated_input() {
        let mut scan = ModeReply::default();
        let replies: Vec<_> =
            b"q\x1b[?1049;2$y\x1b[?25;8$y\x1b[?25;4$y\x1b[?25;1$y\x1b[?1049;3$y\x1b[?1049;0$y"
                .iter()
                .filter_map(|byte| scan.push(*byte).1)
                .collect();
        assert_eq!(
            replies,
            [
                Reply::Alternate(ModeState::Reset),
                Reply::Cursor(ModeState::PermanentlyReset),
                Reply::Cursor(ModeState::Set),
                Reply::Alternate(ModeState::PermanentlySet),
                Reply::Alternate(ModeState::Unsupported),
            ]
        );
    }
}
