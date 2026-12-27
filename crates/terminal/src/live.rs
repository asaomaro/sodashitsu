//! Continuous native terminal input without an accumulated replay journal.
use crate::{
    Config, CwdReader, Error, Limits, Metadata, QueryContext, ResponseRole, Session, View,
};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveConfig {
    pub cols: usize,
    pub rows: usize,
    pub scrollback: usize,
    pub allocated_cells: usize,
    pub max_chunk_bytes: usize,
}
impl Default for LiveConfig {
    fn default() -> Self {
        let scrollback = std::env::var("SODA_SCROLLBACK")
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
            .map(|n| n.clamp(100, 100_000))
            .unwrap_or(5000);
        let allocated_cells = scrollback
            .saturating_add(1000)
            .saturating_mul(512)
            .clamp(2_000_000, 48_000_000);
        Self {
            cols: 132,
            rows: 43,
            scrollback,
            allocated_cells,
            max_chunk_bytes: 8192,
        }
    }
}
/// A bounded live state. The caller owns its PTY, response delivery and deadline timer.
/// Retains parser/grid state, never a journal of accepted bytes or operations.
pub struct LiveSession {
    session: Session,
    max_chunk_bytes: usize,
}
impl LiveSession {
    pub fn new(
        config: LiveConfig,
        context: QueryContext,
        role: ResponseRole,
    ) -> Result<Self, Error> {
        if !(1..=65536).contains(&config.max_chunk_bytes) {
            return Err(Error::InvalidLimits);
        }
        let session = Session::new_with_context_and_role(
            Config {
                cols: config.cols,
                rows: config.rows,
                scrollback: config.scrollback,
                limits: Limits {
                    allocated_cells: config.allocated_cells,
                    ..Limits::default()
                },
            },
            context,
            role,
        )?;
        Ok(Self {
            session,
            max_chunk_bytes: config.max_chunk_bytes,
        })
    }
    fn check_healthy(&mut self) -> Result<(), Error> {
        let result = self.session.healthy();
        if result.is_err() {
            self.session.term.cancel_graphics();
        }
        result
    }
    /// Oversize is rejected before mutations. Poisoned can report partial parser mutations.
    pub fn feed(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.check_healthy()?;
        if bytes.len() > self.max_chunk_bytes {
            return Err(Error::ChunkBudget);
        }
        let now = Instant::now();
        self.expire_graphics(now);
        self.flush_expired(now)?;
        self.session.advance_input(bytes);
        self.check_healthy()
    }
    /// End the byte stream, applying a synchronized update even before its deadline.
    /// Unterminated OSC/DCS are not committed by ending synchronized rendering.
    pub fn finish_input(&mut self) -> Result<(), Error> {
        let result = self.session.healthy().and_then(|()| {
            if self.next_deadline().is_some() {
                self.session.parser.stop_sync(&mut self.session.term);
            }
            self.session.healthy()
        });
        self.session.term.cancel_graphics();
        result
    }
    /// Validate a paired host resize before changing the real PTY.
    pub fn validate_resize(&self, cols: usize, rows: usize) -> Result<(), Error> {
        self.session.healthy()?;
        self.session.config.size(cols, rows).map(|_| ())
    }
    pub fn resize(&mut self, cols: usize, rows: usize) -> Result<(), Error> {
        self.check_healthy()?;
        let size = self.session.config.size(cols, rows)?;
        if size != self.session.size {
            self.session.apply_resize(size);
        }
        Ok(())
    }
    pub fn update_context(&mut self, context: QueryContext) -> Result<(), Error> {
        self.check_healthy()?;
        let result = self.session.apply_context(context);
        if result.is_err() {
            self.session.term.cancel_graphics();
        }
        result
    }
    pub fn graphics_deadline(&self) -> Option<Instant> {
        self.session.term.graphics_deadline()
    }
    pub fn expire_graphics(&mut self, now: Instant) {
        self.session.term.expire_graphics(now);
    }
    /// Drive this deadline from the owner event loop, including while output is idle.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.session.parser.sync_timeout().sync_timeout()
    }
    /// Returns whether an expired synchronized update was applied.
    pub fn flush_expired(&mut self, now: Instant) -> Result<bool, Error> {
        self.check_healthy()?;
        if self.next_deadline().is_some_and(|deadline| deadline <= now) {
            self.session.parser.stop_sync(&mut self.session.term);
            self.check_healthy()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    pub fn view(&self) -> View<'_> {
        self.session.view()
    }
    pub fn metadata(&self) -> Metadata {
        self.session.metadata()
    }
    pub fn cwd_reader(&self) -> CwdReader {
        CwdReader {
            sink: self.session.events.clone(),
        }
    }
    pub fn dimensions(&self) -> (usize, usize) {
        self.session.dimensions()
    }
    pub fn response_role(&self) -> ResponseRole {
        self.session.response_role()
    }
    /// Ownership of these bytes moves to the caller; it must deliver or explicitly fail them.
    pub fn take_responses(&mut self) -> Vec<String> {
        self.session.take_responses()
    }
    /// Drains the most recent OSC 52 clipboard store payload, if any, without clearing `metadata().clipboard()`.
    pub fn take_clipboard_write(&mut self) -> Option<String> {
        self.session.take_clipboard_write()
    }
    pub fn is_poisoned(&self) -> bool {
        self.session.is_poisoned()
    }
    pub fn reset(&mut self) {
        self.session.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4byzwHwAFuQJC7TDWsgAAAABJRU5ErkJggg==";
    const PNG_WITH_TEXT: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAF3pUWHRub3RlAAB4nMvIzBiFo3AU4oAABJFGoDZ1EpQAAAANSURBVHicY/hvLPAfAAW5AkLtMNayAAAAAElFTkSuQmCC";

    fn session(cols: usize, rows: usize, history: usize) -> LiveSession {
        LiveSession::new(
            LiveConfig {
                cols,
                rows,
                scrollback: history,
                ..LiveConfig::default()
            },
            QueryContext::default(),
            ResponseRole::Owner,
        )
        .unwrap()
    }

    fn image(cols: usize, rows: usize, png: &str, size: usize, end: &str) -> String {
        format!(
            "\x1b]1337;File=inline=1;size={size};width={cols};height={rows};preserveAspectRatio=0:{png}{end}"
        )
    }

    fn write(session: &mut LiveSession, bytes: &str) {
        session.feed(bytes.as_bytes()).unwrap();
    }

    fn tile_coordinates(
        buffer: crate::BufferView<'_>,
        line: i32,
        column: usize,
    ) -> Option<(u64, usize, usize)> {
        let tile = buffer.cell(line, column)?.0.inline_image()?;
        Some((tile.image.id, tile.x, tile.y))
    }

    #[test]
    fn logical_tail_joins_soft_wraps_and_keeps_a_bounded_utf8_suffix() {
        let mut live = session(8, 4, 16);
        write(&mut live, "discard\r\nlong-path/part\r\n試験é\r\n");
        let buffer = live.view().active();
        assert_eq!(buffer.logical_tail(2, 512), ["long-path/part", "試験é"]);
        assert_eq!(buffer.logical_tail(1, 6), ["験é"]);
        assert_eq!(buffer.logical_tail(2, 0), Vec::<String>::new());
        assert_eq!(buffer.logical_tail(0, 32), Vec::<String>::new());
    }

    #[test]
    fn inline_png_follows_split_osc_cells_right_edge_and_bottom_scroll() {
        let mut session = session(5, 3, 4);
        write(&mut session, "\x1b[3;4H");
        let output = image(3, 2, PNG_WITH_TEXT, 105, "\x1b\\");
        for byte in &output.as_bytes()[..output.len() - 1] {
            session.feed(std::slice::from_ref(byte)).unwrap();
        }
        assert_eq!(session.view().active().cursor(), (3, 2));
        assert!(!session.session.term.has_inline_images());
        write(&mut session, "\\");
        let view = session.view().active();
        assert_eq!(view.history_lines(), 1);
        assert_eq!(view.cursor(), (3, 2));
        assert_eq!(tile_coordinates(view, 1, 3), Some((1, 0, 0)));
        assert_eq!(tile_coordinates(view, 1, 4), Some((1, 1, 0)));
        assert_eq!(tile_coordinates(view, 2, 3), Some((1, 0, 1)));
        assert_eq!(tile_coordinates(view, 2, 4), Some((1, 1, 1)));
        assert_eq!(tile_coordinates(view, 2, 2), None);
        let retained = view.cell(1, 3).unwrap().0.inline_image().unwrap();
        assert_eq!(retained.image.base64, PNG);

        write(&mut session, "Z\x1b[6n");
        assert_eq!(session.take_responses(), vec!["\x1b[3;5R"]);
        let view = session.view().active();
        assert_eq!(view.cell(2, 3).unwrap().character(), 'Z');
        assert_eq!(tile_coordinates(view, 2, 3), None);
        assert_eq!(tile_coordinates(view, 2, 4), Some((1, 1, 1)));
    }

    #[test]
    fn inline_png_reflows_with_cells_and_keeps_alternate_images_separate() {
        let mut session = session(6, 4, 6);
        write(&mut session, "ABCDQ\x1b[1;4H");
        write(&mut session, &image(2, 1, PNG, 70, "\x07"));
        let normal = session.view().normal();
        assert_eq!(tile_coordinates(normal, 0, 3), Some((1, 0, 0)));
        assert_eq!(tile_coordinates(normal, 0, 4), Some((1, 1, 0)));
        write(&mut session, "\x1b[?1049h\x1b[1;1H");
        write(&mut session, &image(1, 1, PNG, 70, "\x07"));
        assert!(session.view().alternate_active());
        assert_eq!(
            tile_coordinates(session.view().alternate(), 0, 0),
            Some((2, 0, 0))
        );
        assert_eq!(
            tile_coordinates(session.view().normal(), 0, 3),
            Some((1, 0, 0))
        );
        write(&mut session, "\x1b[?1049l");
        session.resize(4, 4).unwrap();
        let normal = session.view().normal();
        assert_eq!(normal.cell(-1, 3).unwrap().character(), 'D');
        assert_eq!(normal.cell(0, 0).unwrap().character(), 'Q');
        assert_eq!(tile_coordinates(normal, -1, 3), Some((1, 0, 0)));
        assert_eq!(tile_coordinates(normal, 0, 0), Some((1, 1, 0)));
        write(&mut session, "\x1bc");
        assert!(!session.view().alternate_active());
        assert_eq!(tile_coordinates(session.view().active(), 0, 3), None);
        write(&mut session, &image(1, 1, PNG, 70, "\x07"));
        assert_eq!(
            tile_coordinates(session.view().active(), 0, 0),
            Some((3, 0, 0))
        );
    }

    #[test]
    fn inline_png_bounds_and_parser_recover_without_moving_the_cursor() {
        let mut session = session(12, 4, 8);
        let valid = image(1, 1, PNG, 70, "\x07");
        for invalid in [
            image(2, 2, PNG, 71, "\x07"),
            image(513, 2, PNG, 70, "\x07"),
            image(1, 1, &format!("{PNG}AAAA"), 73, "\x07"),
            image(1, 1, &"A".repeat(66_000), 49_500, "\x07"),
            valid.replace("inline=1", "inl\tine=1"),
            valid.replace("width=1", "width=1;width=1"),
            valid.replace(&PNG[80..84], "AAAA"),
            valid.replace("\x07", "\x18"),
            valid.replace("\x07", "\x1b[0m"),
        ] {
            for chunk in invalid.as_bytes().chunks(4096) {
                session.feed(chunk).unwrap();
            }
            assert!(!session.session.term.has_inline_images());
            assert_eq!(session.view().active().cursor(), (0, 0));
        }
        write(&mut session, "TEXT");
        assert_eq!(session.view().active().cell(0, 3).unwrap().character(), 'T');
        let mut output = String::new();
        for col in 1..=9 {
            write!(output, "\x1b[1;{col}H{valid}").unwrap();
        }
        write(&mut session, &output);
        assert_eq!(
            tile_coordinates(session.view().active(), 0, 7),
            Some((8, 0, 0))
        );
        assert_eq!(tile_coordinates(session.view().active(), 0, 8), None);
        write(&mut session, "\x1b[1;1H\x1b[1X\x1b[1;9H");
        write(&mut session, &valid);
        assert_eq!(
            tile_coordinates(session.view().active(), 0, 8),
            Some((9, 0, 0))
        );
        write(&mut session, "\x1b[4;1H\n");
        assert_eq!(
            tile_coordinates(session.view().active(), -1, 8),
            Some((9, 0, 0))
        );
        write(&mut session, "\x1b[3J\x1b[1;1H");
        assert_eq!(session.view().active().history_lines(), 0);
        write(&mut session, &valid);
        assert_eq!(
            tile_coordinates(session.view().active(), 0, 0),
            Some((10, 0, 0))
        );
    }

    #[test]
    fn sixel_uses_context_metrics_and_cancels_on_change_and_eof() {
        let mut live = session(10, 3, 4);
        let mut context = QueryContext::default();
        write(&mut live, "\x1bPq\"1;1;1;6#1;2;100;0;0~\x1b\\");
        assert!(!live.session.term.has_inline_images());
        context.cell_pixels = Some(crate::CellPixels::new(2, 6).unwrap());
        live.update_context(context).unwrap();
        write(&mut live, "\x1bPq\"1;1;1;6#1;2;100;0;0~");
        assert!(live.graphics_deadline().is_some());
        live.update_context(context).unwrap();
        assert!(live.graphics_deadline().is_some());
        context.cell_pixels = Some(crate::CellPixels::new(3, 6).unwrap());
        live.update_context(context).unwrap();
        assert!(live.graphics_deadline().is_none());
        write(&mut live, "\x1b\\X\x1bPq\"1;1;1;6#1;2;100;0;0~");
        assert!(!live.session.term.has_inline_images());
        live.finish_input().unwrap();
        assert!(live.graphics_deadline().is_none());
        write(&mut live, "\x1b\\\x1bPq\"1;1;1;6#1;2;100;0;0~\x1b\\");
        assert!(live.session.term.has_inline_images());
    }

    #[test]
    fn poison_during_sync_replay_and_context_notification_releases_graphics() {
        let start = "\x1b_Ga=T,s=1,v=1,c=1,r=1,m=1;\x1b\\";
        let mut sync = session(12, 3, 8);
        write(&mut sync, &"\x1b[5n".repeat(crate::RESPONSE_COUNT));
        write(&mut sync, start);
        write(&mut sync, "\x1b[?2026h\x1b[5n");
        assert!(sync.graphics_deadline().is_some());
        let deadline = sync.next_deadline().unwrap();
        assert_eq!(sync.flush_expired(deadline), Err(Error::Poisoned));
        assert!(sync.graphics_deadline().is_none());

        let mut colors = session(12, 3, 8);
        write(&mut colors, "\x1b[?2031h");
        write(&mut colors, &"\x1b[5n".repeat(crate::RESPONSE_COUNT));
        write(&mut colors, start);
        assert!(colors.graphics_deadline().is_some());
        let context = QueryContext {
            appearance: Some(crate::Appearance::Dark),
            ..QueryContext::default()
        };
        assert_eq!(colors.update_context(context), Err(Error::Poisoned));
        assert!(colors.graphics_deadline().is_none());
    }

    #[test]
    fn kitty_split_rgba_and_cursor() {
        let mut session = session(5, 3, 4);
        write(
            &mut session,
            "\x1b[2;2H\x1b_Ga=T,f=32,s=1,v=1,c=2,r=2,m=1;\x1b\\",
        );
        assert!(session.graphics_deadline().is_some());
        assert!(session.next_deadline().is_none());
        write(&mut session, "\x1b_Gm=1;/wCAQA==\x1b");
        assert!(!session.session.term.has_inline_images());
        write(&mut session, "\\\x1b_Gm=0;\x1b\\");
        assert!(session.graphics_deadline().is_none());
        let view = session.view().active();
        assert_eq!(view.cursor(), (3, 2));
        assert_eq!(tile_coordinates(view, 1, 1), Some((1, 0, 0)));
        assert_eq!(tile_coordinates(view, 2, 2), Some((1, 1, 1)));
    }

    #[test]
    fn kitty_abort_expiry_and_recovery() {
        let mut session = session(10, 3, 4);
        let start = "\x1b_Ga=T,s=1,v=1,c=1,r=1,m=1;\x1b\\";
        let finish = "\x1b_Gm=0;/wCAQA==\x1b\\";
        for cancel in ["\x18", "\x1a", "\x1bc"] {
            write(&mut session, start);
            write(&mut session, cancel);
            write(&mut session, finish);
            assert!(!session.session.term.has_inline_images());
        }
        write(&mut session, start);
        write(&mut session, "\x1b_Ga=T,s=1,v=1,c=1,r=1,m=0;");
        let deadline = session.graphics_deadline().unwrap();
        session.expire_graphics(deadline);
        write(&mut session, "/wCAQA==\x1b\\X");
        assert!(session.graphics_deadline().is_none());
        assert!(!session.session.term.has_inline_images());
        write(&mut session, "\x1b_Ga=T,s=1,v=1,c=1,r=1;/wCAQA==\x1b\\");
        assert!(session.session.term.has_inline_images());
        write(&mut session, start);
        session.finish_input().unwrap();
        assert!(session.graphics_deadline().is_none());
    }

    #[test]
    fn kitty_eof_cleans_poison_and_flushes_healthy_sync() {
        let mut live = session(12, 3, 8);
        write(&mut live, "\x1b_Ga=T,s=1,v=1,c=1,r=1,m=1\x1b\\");
        write(&mut live, "\x1b[?2026hvisible");
        assert!(live.next_deadline().is_some());
        live.finish_input().unwrap();
        assert!(live.graphics_deadline().is_none());
        assert_eq!(live.view().active().cell(0, 0).unwrap().character(), 'v');
        write(&mut live, "\x1b_Ga=T,s=1,v=1,c=1,r=1,m=1\x1b\\");
        assert_eq!(live.feed(&b"\x1b[5n".repeat(1500)), Err(Error::Poisoned));
        assert!(live.graphics_deadline().is_none());
        assert_eq!(live.finish_input(), Err(Error::Poisoned));
        assert!(live.graphics_deadline().is_none());
    }

    #[test]
    fn kitty_shares_asset_slots_and_releases_erased_cells() {
        let mut live = session(12, 3, 8);
        let kitty = "\x1b_Ga=T,s=1,v=1,c=1,r=1;/wCAQA==\x1b\\";
        for col in 1..=7 {
            write(&mut live, &format!("\x1b[1;{col}H{kitty}"));
        }
        write(&mut live, "\x1b[1;8H");
        write(&mut live, &image(1, 1, PNG, 70, "\x07"));
        write(&mut live, "\x1b[1;9H");
        write(&mut live, kitty);
        assert_eq!(tile_coordinates(live.view().active(), 0, 8), None);
        write(&mut live, "\x1b[1;1H\x1b[1X\x1b[1;9H");
        write(&mut live, kitty);
        assert_eq!(
            tile_coordinates(live.view().active(), 0, 8),
            Some((9, 0, 0))
        );
    }

    #[test]
    fn kitty_rejects_malformed_frames_then_resumes_text_and_valid_image() {
        let mut live = session(12, 3, 8);
        for bad in [
            "\x1b_Ga=T,s=1,v=1,c=1,r=1;AAAA\x1b\\",
            "\x1b_Ga=T,s=1,v=1,c=1,r=1;/wCAQ===\x1b\\",
            "\x1b_Ga=T,s=1,v=1,c=1,r=1,m=1\x1b\\\x1b_Gm=0;/wCAQA==AAAA\x1b\\",
            "\x1b_Ga=T,s=1,v=1,c=1,r=1,m=1\x1b\\\x1b_Gm=1;AAAA\x1b[0m",
        ] {
            write(&mut live, bad);
            assert!(live.graphics_deadline().is_none());
            assert!(!live.session.term.has_inline_images());
        }
        write(&mut live, "X\x1b_Ga=T,s=1,v=1,c=1,r=1;/wCAQA==\x1b\\Y");
        assert_eq!(live.view().active().cell(0, 0).unwrap().character(), 'X');
        assert!(live.session.term.has_inline_images());
        assert_eq!(live.view().active().cell(0, 2).unwrap().character(), 'Y');
    }

    #[test]
    fn kitty_sync_buffer_defers_start_and_does_not_extend_existing_deadline() {
        let start = "\x1b_Ga=T,s=1,v=1,c=1,r=1,m=1\x1b\\";
        let mut live = session(12, 3, 8);
        write(&mut live, "\x1b[?2026h");
        write(&mut live, start);
        assert!(live.graphics_deadline().is_none());
        write(&mut live, "\x1b[?2026l");
        assert!(live.graphics_deadline().is_some());
        live.finish_input().unwrap();
        assert!(live.graphics_deadline().is_none());
        write(&mut live, start);
        let deadline = live.graphics_deadline().unwrap();
        write(&mut live, "\x1b[?2026h\x1b_Gm=0;/wCAQA==\x1b\\");
        live.expire_graphics(deadline);
        write(&mut live, "\x1b[?2026l");
        assert!(!live.session.term.has_inline_images());
        write(&mut live, "\x1b_Ga=T,s=1,v=1,c=1,r=1;/wCAQA==\x1b\\");
        assert!(live.session.term.has_inline_images());
    }

    #[test]
    #[ignore = "requires the separately captured Chafa PTY fixture"]
    fn captured_chafa_split_image() {
        let fixture = std::env::var_os("SODA_KITTY_FIXTURE").unwrap();
        let bytes = std::fs::read(fixture).unwrap();
        let mut live = session(12, 4, 8);
        for chunk in bytes.chunks(127) {
            live.feed(chunk).unwrap();
        }
        assert!(live.graphics_deadline().is_none());
        let view = live.view().active();
        assert_eq!(tile_coordinates(view, 0, 0), Some((1, 0, 0)));
        assert_eq!(tile_coordinates(view, 1, 3), Some((1, 3, 1)));
        assert_eq!(view.cursor(), (4, 2));
    }

    #[test]
    fn kitty_right_bottom_and_pending_wrap_position_next_text() {
        let kitty = "\x1b_Ga=T,s=1,v=1,c=3,r=2;/wCAQA==\x1b\\";
        for (prefix, expected_cursor, expected_history, first, last) in [
            ("\x1b[1;4H", (4, 1), 0, (0, 3), (1, 4)),
            ("\x1b[3;4H", (4, 2), 1, (1, 3), (2, 4)),
        ] {
            let mut live = session(5, 3, 4);
            write(&mut live, prefix);
            write(&mut live, kitty);
            let view = live.view().active();
            assert_eq!(view.cursor(), expected_cursor);
            assert_eq!(view.history_lines(), expected_history);
            assert_eq!(tile_coordinates(view, first.0, first.1), Some((1, 0, 0)));
            assert_eq!(tile_coordinates(view, last.0, last.1), Some((1, 1, 1)));
            write(&mut live, "Z");
            assert_eq!(
                live.view()
                    .active()
                    .cell(expected_cursor.1 as i32, 4)
                    .unwrap()
                    .character(),
                'Z'
            );
        }
        let mut live = session(5, 3, 4);
        write(&mut live, "ABCDE");
        write(&mut live, "\x1b_Ga=T,s=1,v=1,c=1,r=1;/wCAQA==\x1b\\Z");
        let view = live.view().active();
        assert_eq!(view.cell(0, 4).unwrap().character(), 'Z');
        assert_eq!(view.cell(1, 0).unwrap().character(), ' ');
    }

    #[test]
    fn continuous_input_exceeds_finite_budgets_without_retaining_journal() {
        let mut session = LiveSession::new(
            LiveConfig {
                cols: 12,
                rows: 3,
                scrollback: 8,
                max_chunk_bytes: 65536,
                ..LiveConfig::default()
            },
            QueryContext::default(),
            ResponseRole::Owner,
        )
        .unwrap();
        let bytes = vec![b'x'; 65536];
        for _ in 0..1025 {
            session.feed(&bytes).unwrap();
        }
        for _ in 0..1_000_001 {
            session.feed(b"\r").unwrap();
        }
        assert_eq!(session.session.accepted_input_bytes(), 0);
        assert_eq!(session.session.operation_count(), 0);
        assert!(session.session.operations.is_empty());
        assert!(session.view().normal().history_lines() <= 8);
        assert!(session.take_responses().is_empty());
        for columns in [10, 12].into_iter().cycle().take(70_000) {
            session.resize(columns, 3).unwrap();
            session.update_context(QueryContext::default()).unwrap();
        }
        assert_eq!(session.session.operation_count(), 0);
    }

    #[test]
    fn kitty_extra_protocols_rgb_png_store_delete_query_and_cursor_invariance() {
        let mut live = session(12, 4, 8);
        let mut ctx = QueryContext::default();
        ctx.cell_pixels = Some(crate::CellPixels::new(8, 16).unwrap());
        live.update_context(ctx).unwrap();

        // f=24 RGB with multi-row r=2 and C=1 preserves cursor (line=0, col=1)
        write(
            &mut live,
            "A\x1b_Ga=T,f=24,s=1,v=1,c=2,r=2,C=1,z=-1;/wAA\x1b\\B",
        );
        assert!(live.session.term.has_inline_images());
        let view = live.view().active();
        assert_eq!(view.cell(0, 0).unwrap().character(), 'A');
        assert_eq!(view.cell(0, 1).unwrap().character(), 'B');
        assert!(view.cell(1, 1).unwrap().0.inline_image().is_some());

        // a=t store + a=p put + a=d (d=i keeps stored, d=I frees stored)
        // Minimal valid 1x1 red RGBA PNG (68 bytes)
        let png_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        write(&mut live, &format!("\x1b_Ga=t,f=100,i=42;{png_b64}\x1b\\"));
        write(&mut live, "\x1b[3;1H\x1b_Ga=p,i=42\x1b\\");
        assert!(
            live.view()
                .active()
                .cell(2, 0)
                .unwrap()
                .0
                .inline_image()
                .is_some()
        );

        // Lowercase d=i removes grid placement but keeps stored image for a=p
        write(&mut live, "\x1b_Ga=d,d=i,i=42\x1b\\");
        assert!(
            live.view()
                .active()
                .cell(2, 0)
                .unwrap()
                .0
                .inline_image()
                .is_none()
        );
        write(&mut live, "\x1b[3;1H\x1b_Ga=p,i=42\x1b\\");
        assert!(
            live.view()
                .active()
                .cell(2, 0)
                .unwrap()
                .0
                .inline_image()
                .is_some()
        );

        // Uppercase d=I removes grid placement AND frees stored image
        write(&mut live, "\x1b_Ga=d,d=I,i=42\x1b\\");
        assert!(
            live.view()
                .active()
                .cell(2, 0)
                .unwrap()
                .0
                .inline_image()
                .is_none()
        );
        write(&mut live, "\x1b[3;1H\x1b_Ga=p,i=42\x1b\\");
        assert!(
            live.view()
                .active()
                .cell(2, 0)
                .unwrap()
                .0
                .inline_image()
                .is_none()
        );

        // a=q responses (OK and ENOTSUP for t=f / o=z) and q=1/q=2 suppression
        let _ = live.take_responses();
        write(&mut live, "\x1b_Ga=q,i=7,f=100,t=d\x1b\\");
        write(&mut live, "\x1b_Ga=q,i=8,t=f\x1b\\");
        write(&mut live, "\x1b_Ga=q,i=9,o=z\x1b\\");
        write(&mut live, "\x1b_Ga=q,i=10,q=1,f=32\x1b\\");
        write(&mut live, "\x1b_Ga=q,i=11,q=2,t=f\x1b\\");
        let responses = live.take_responses();
        assert_eq!(
            responses,
            vec![
                "\x1b_Gi=7;OK\x1b\\".to_string(),
                "\x1b_Gi=8;ENOTSUP\x1b\\".to_string(),
                "\x1b_Gi=9;ENOTSUP\x1b\\".to_string(),
            ]
        );

        // Rejected t=f followed by plain text & valid chunked f=100 PNG auto-sized
        write(&mut live, "\x1b_Ga=d,d=A\x1b\\");
        assert!(!live.session.term.has_inline_images());
        write(&mut live, "\x1b_Ga=T,t=f,f=100;L2V0Yy9wYXNzd2Q=\x1b\\");
        assert!(!live.session.term.has_inline_images());
        let split = (png_b64.len() / 2) & !3;
        write(
            &mut live,
            &format!(
                "\x1b[1;1HQ\x1b_Ga=T,f=100,m=1;{}\x1b\\\x1b_Gm=0;{}\x1b\\R",
                &png_b64[..split],
                &png_b64[split..]
            ),
        );
        let view = live.view().active();
        assert_eq!(view.cell(0, 0).unwrap().character(), 'Q');
        assert!(view.cell(0, 1).unwrap().0.inline_image().is_some());
        assert_eq!(view.cell(0, 2).unwrap().character(), 'R');
    }

    #[test]
    fn sixel_extra_protocols_omitted_raster_vt340_default_palette_and_recovery() {
        let mut live = session(12, 4, 8);
        let mut ctx = QueryContext::default();
        ctx.cell_pixels = Some(crate::CellPixels::new(2, 6).unwrap());
        live.update_context(ctx).unwrap();

        // Omitted raster + VT340 default #2 (red)
        write(&mut live, "\x1b[1;1H\x1bPq#2~~\x1b\\");
        assert!(
            live.view()
                .active()
                .cell(0, 0)
                .unwrap()
                .0
                .inline_image()
                .is_some()
        );

        // 2-param VT340 raster ("2;1) + default #1 (blue)
        write(&mut live, "\x1b[2;1H\x1bPq\"2;1#1~\x1b\\");
        assert!(
            live.view()
                .active()
                .cell(1, 0)
                .unwrap()
                .0
                .inline_image()
                .is_some()
        );

        // Undefined #16 and #256 rejected cleanly, subsequent text continues
        write(&mut live, "\x1b[3;1H\x1bPq#16~\x1b\\\x1bPq#256~\x1b\\OK");
        let view = live.view().active();
        assert!(view.cell(2, 0).unwrap().0.inline_image().is_none());
        assert_eq!(view.cell(2, 0).unwrap().character(), 'O');
        assert_eq!(view.cell(2, 1).unwrap().character(), 'K');
    }
}
