//! Native Windows console terminal implementation matching `tty.rs` for the full TUI.
use crate::{
    graphics::{GraphicsBudget, GraphicsMode},
    input::Decoder,
    screen::{CursorMode, Size},
};
use sodashitsu_protocol::pane_invocation::Target;
use std::{
    collections::VecDeque,
    io::{self, Write},
    mem::zeroed,
    ptr::null_mut,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::mpsc;
use windows_sys::Win32::Foundation::{
    ERROR_OPERATION_ABORTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Console::{
    CONSOLE_SCREEN_BUFFER_INFO, ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, ENABLE_PROCESSED_INPUT,
    ENABLE_VIRTUAL_TERMINAL_INPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode,
    GetConsoleOutputCP, GetConsoleScreenBufferInfo, GetStdHandle, STD_INPUT_HANDLE,
    STD_OUTPUT_HANDLE, SetConsoleMode, SetConsoleOutputCP,
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn ReadFile(
        h_file: HANDLE,
        lp_buffer: *mut u8,
        n_number_of_bytes_to_read: u32,
        lp_number_of_bytes_read: *mut u32,
        lp_overlapped: *mut core::ffi::c_void,
    ) -> i32;
}

#[derive(Clone, Copy)]
pub(crate) enum ImageScope {
    Pane(Target),
    Screen,
}

pub(crate) struct ImageFrame;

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

pub(crate) fn console_size_now() -> io::Result<Size> {
    let stdout_handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if stdout_handle.is_null() || stdout_handle == INVALID_HANDLE_VALUE {
        return Ok(Size {
            columns: 120,
            rows: 36,
        });
    }
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { zeroed() };
    if unsafe { GetConsoleScreenBufferInfo(stdout_handle, &mut info) } != 0 {
        let w = i32::from(info.srWindow.Right) - i32::from(info.srWindow.Left) + 1;
        let h = i32::from(info.srWindow.Bottom) - i32::from(info.srWindow.Top) + 1;
        if w > 0 && h > 0 {
            return Ok(Size {
                columns: w as usize,
                rows: h as usize,
            });
        }
    }
    Ok(Size {
        columns: 120,
        rows: 36,
    })
}

pub(crate) struct Terminal {
    stdin_handle: HANDLE,
    stdout_handle: HANDLE,
    orig_in: Option<u32>,
    orig_out: Option<u32>,
    orig_cp: Option<u32>,
    entered: bool,
    mouse_enabled: bool,
    budget: Arc<GraphicsBudget>,
    writer: Arc<tokio::sync::Mutex<()>>,
    input_rx: tokio::sync::Mutex<mpsc::Receiver<Vec<u8>>>,
    buffered: Mutex<VecDeque<u8>>,
    stop_reader: Arc<AtomicBool>,
}

// SAFETY: Win32 console HANDLEs are process-wide kernel handles valid across threads.
unsafe impl Send for Terminal {}
unsafe impl Sync for Terminal {}

impl Terminal {
    pub(crate) fn graphics_budget(&self) -> Arc<GraphicsBudget> {
        self.budget.clone()
    }

    pub(crate) fn image_repaint_needed(&self) -> bool {
        false
    }

    pub(crate) fn consume_image_repaint(&self) {}

    pub(crate) fn image_mode(&self) -> GraphicsMode {
        GraphicsMode::Text
    }

    pub(crate) fn has_sixel(&self) -> bool {
        false
    }

    pub(crate) fn has_images(&self) -> bool {
        false
    }

    pub(crate) fn free_kitty_ids(&self, _scope: ImageScope) -> Vec<u32> {
        Vec::new()
    }

    pub(crate) fn begin_frame(
        &self,
        _scope: ImageScope,
        _ids: Vec<u32>,
        _sixel: bool,
    ) -> io::Result<(String, ImageFrame)> {
        Ok((String::new(), ImageFrame))
    }

    pub(crate) fn finish_frame(&self, _frame: ImageFrame, _owners: Vec<(Target, Vec<u32>)>) {}

    pub(crate) fn abort_frame(&self, _frame: ImageFrame) {}

    pub(crate) async fn cleanup_images(&self) -> io::Result<()> {
        Ok(())
    }

    pub(crate) fn open() -> io::Result<Self> {
        let stdin_handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        let stdout_handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        if stdin_handle.is_null()
            || stdin_handle == INVALID_HANDLE_VALUE
            || stdout_handle.is_null()
            || stdout_handle == INVALID_HANDLE_VALUE
        {
            return Err(io::Error::other("no console handle available"));
        }
        let mut mode: u32 = 0;
        let is_console_in = unsafe { GetConsoleMode(stdin_handle, &mut mode) != 0 };
        let is_console_out = unsafe { GetConsoleMode(stdout_handle, &mut mode) != 0 };
        if !is_console_in && !is_console_out {
            return Err(io::Error::other("not a Windows console"));
        }
        let (_tx, rx) = mpsc::channel(64);
        Ok(Self {
            stdin_handle,
            stdout_handle,
            orig_in: None,
            orig_out: None,
            orig_cp: None,
            entered: false,
            mouse_enabled: false,
            budget: Arc::new(GraphicsBudget::default()),
            writer: Arc::new(tokio::sync::Mutex::new(())),
            input_rx: tokio::sync::Mutex::new(rx),
            buffered: Mutex::new(VecDeque::new()),
            stop_reader: Arc::new(AtomicBool::new(false)),
        })
    }

    pub(crate) async fn enter(
        &mut self,
        _prefixed: &mut bool,
        decoder: Option<&mut Decoder>,
        workspace_mouse: bool,
    ) -> io::Result<Entered> {
        let interactive = decoder.is_some();
        unsafe {
            let prev_cp = GetConsoleOutputCP();
            if prev_cp != 0 && prev_cp != 65001 {
                let _ = SetConsoleOutputCP(65001);
                self.orig_cp = Some(prev_cp);
            }
            let mut mode: u32 = 0;
            if GetConsoleMode(self.stdin_handle, &mut mode) != 0 {
                self.orig_in = Some(mode);
                let raw = (mode
                    & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT))
                    | ENABLE_VIRTUAL_TERMINAL_INPUT;
                let _ = SetConsoleMode(self.stdin_handle, raw);
            }
            if GetConsoleMode(self.stdout_handle, &mut mode) != 0 {
                self.orig_out = Some(mode);
                let _ = SetConsoleMode(
                    self.stdout_handle,
                    mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING,
                );
            }
        }

        let mut init_seq = String::from("\x1b[22;0t\x1b[?1049h\x1b[?1004h");
        if interactive {
            init_seq.push_str("\x1b[?2004h");
        }
        if workspace_mouse {
            init_seq.push_str("\x1b[?1000h\x1b[?1002h\x1b[?1006h");
            self.mouse_enabled = true;
        }
        init_seq.push_str("\x1b[H");
        {
            let mut out = io::stdout().lock();
            out.write_all(init_seq.as_bytes())?;
            out.flush()?;
        }
        self.entered = true;

        // Start dedicated Win32 ReadFile input reader thread.
        let (tx, rx) = mpsc::channel::<Vec<u8>>(64);
        *self.input_rx.lock().await = rx;
        let stop = self.stop_reader.clone();
        let handle_raw = self.stdin_handle as usize;
        std::thread::spawn(move || {
            let handle = handle_raw as HANDLE;
            let mut mode: u32 = 0;
            let is_console = unsafe { GetConsoleMode(handle, &mut mode) != 0 };
            let mut buf = [0u8; 1024];
            while !stop.load(Ordering::Acquire) {
                let mut read_bytes: u32 = 0;
                let ok = unsafe {
                    ReadFile(
                        handle,
                        buf.as_mut_ptr(),
                        buf.len() as u32,
                        &mut read_bytes,
                        null_mut(),
                    )
                };
                if ok != 0 {
                    if read_bytes == 0 {
                        if is_console {
                            std::thread::sleep(Duration::from_millis(10));
                            continue;
                        }
                        break;
                    }
                    if tx.blocking_send(buf[..read_bytes as usize].to_vec()).is_err() {
                        break;
                    }
                } else {
                    let err = unsafe { GetLastError() };
                    if is_console && err == ERROR_OPERATION_ABORTED {
                        std::thread::sleep(Duration::from_millis(10));
                        continue;
                    }
                    break;
                }
            }
        });

        Ok(Entered::Viewer(CursorMode::Terminal))
    }

    pub(crate) fn mouse_enabled(&self) -> bool {
        self.mouse_enabled
    }

    pub(crate) fn size(&self) -> io::Result<Size> {
        console_size_now()
    }

    pub(crate) async fn read_view_input(&self, prefixed: &mut bool) -> io::Result<bool> {
        let mut buf = [0u8; 64];
        let n = self.read_input(&mut buf).await?;
        if n == 0 {
            return Ok(true);
        }
        for &b in &buf[..n] {
            if *prefixed {
                *prefixed = false;
                if b == b'q' || b == b'Q' {
                    return Ok(true);
                }
            } else if b == 0x02 {
                *prefixed = true;
            }
        }
        Ok(false)
    }

    pub(crate) async fn resized(&self) -> io::Result<()> {
        Ok(())
    }

    pub(crate) async fn read_input(&self, bytes: &mut [u8]) -> io::Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        {
            let mut buffered = self.buffered.lock().unwrap();
            if !buffered.is_empty() {
                let mut count = 0;
                while count < bytes.len() {
                    if let Some(b) = buffered.pop_front() {
                        bytes[count] = b;
                        count += 1;
                    } else {
                        break;
                    }
                }
                return Ok(count);
            }
        }
        let mut rx = self.input_rx.lock().await;
        match rx.recv().await {
            Some(chunk) => {
                let take = chunk.len().min(bytes.len());
                bytes[..take].copy_from_slice(&chunk[..take]);
                if take < chunk.len() {
                    let mut buffered = self.buffered.lock().unwrap();
                    buffered.extend(&chunk[take..]);
                }
                Ok(take)
            }
            None => Ok(0),
        }
    }

    pub(crate) fn pending_input(&self) -> io::Result<usize> {
        Ok(self.buffered.lock().unwrap().len())
    }

    pub(crate) async fn write(&self, data: &[u8]) -> io::Result<()> {
        let _guard = self.writer.lock().await;
        let mut out = io::stdout().lock();
        out.write_all(data)?;
        out.flush()
    }

    pub(crate) async fn frame_writer(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.writer.lock().await
    }

    pub(crate) async fn write_frame_part(
        &self,
        _guard: &tokio::sync::MutexGuard<'_, ()>,
        data: &[u8],
    ) -> io::Result<()> {
        let mut out = io::stdout().lock();
        out.write_all(data)?;
        out.flush()
    }

    pub(crate) fn flush_resize_query(&self) -> io::Result<()> {
        Ok(())
    }

    pub(crate) async fn copy_writer(&self) -> tokio::sync::OwnedMutexGuard<()> {
        self.writer.clone().lock_owned().await
    }

    pub(crate) async fn send_osc52(
        &self,
        guard: tokio::sync::OwnedMutexGuard<()>,
        text: &str,
    ) -> io::Result<Osc52Outcome> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let _guard = guard;
        let data = format!("\x1b]52;c;{}\x1b\\", STANDARD.encode(text));
        let mut out = io::stdout().lock();
        match out.write_all(data.as_bytes()).and_then(|()| out.flush()) {
            Ok(()) => Ok(Osc52Outcome::Sent),
            Err(_) => Ok(Osc52Outcome::NotSent),
        }
    }

    pub(crate) async fn restore(&mut self) -> io::Result<()> {
        self.restore_sync();
        Ok(())
    }

    fn restore_sync(&mut self) {
        self.stop_reader.store(true, Ordering::Release);
        if self.entered {
            self.entered = false;
            let mut out = io::stdout().lock();
            let _ = out.write_all(
                b"\x1b[?1006l\x1b[?1002l\x1b[?1000l\x1b[?1004l\x1b[?2004l\x1b[?25h\x1b[0m\x1b[?1049l\x1b[23;0t",
            );
            let _ = out.flush();
        }
        unsafe {
            if let Some(mode) = self.orig_in.take() {
                let _ = SetConsoleMode(self.stdin_handle, mode);
            }
            if let Some(mode) = self.orig_out.take() {
                let _ = SetConsoleMode(self.stdout_handle, mode);
            }
            if let Some(cp) = self.orig_cp.take() {
                let _ = SetConsoleOutputCP(cp);
            }
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.restore_sync();
    }
}
