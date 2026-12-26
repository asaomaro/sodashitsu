//! Synchronous native terminal events over bounded, session-owned state.
use crate::{Metadata, QueryContext, ResponseRole, Responses, Size};
use alacritty_terminal::event::{Event, WindowSize};

pub(crate) struct State {
    pub role: ResponseRole,
    pub responses: Responses,
    pub context: QueryContext,
    pub metadata: Metadata,
    pub size: Size,
}
impl State {
    pub fn new(context: QueryContext, role: ResponseRole, size: Size) -> Self {
        Self {
            role,
            responses: Responses::default(),
            context,
            metadata: Metadata::default(),
            size,
        }
    }
    pub fn update_context(&mut self, context: QueryContext, subscribed: bool) {
        let colors_changed = context.palette != self.context.palette
            || context.appearance != self.context.appearance;
        self.context = context;
        if self.role == ResponseRole::Owner
            && subscribed
            && colors_changed
            && let Some(appearance) = self.context.appearance
        {
            self.responses.push(appearance.report().into());
        }
    }
    pub fn event(&mut self, event: Event) {
        if self.responses.overflow {
            return;
        }
        let owner = self.role == ResponseRole::Owner;
        match event {
            Event::PtyWrite(text) if owner => self.responses.push(text),
            Event::ColorRequest(index, format) if owner => {
                if let Some(color) = self.context.palette.color(index) {
                    self.responses.push(format(color));
                }
            }
            Event::TextAreaSizeRequest(format) if owner => {
                if let Some(cell) = self.context.cell_pixels {
                    self.responses.push(format(WindowSize {
                        num_lines: self.size.rows as u16,
                        num_cols: self.size.cols as u16,
                        cell_width: cell.width(),
                        cell_height: cell.height(),
                    }));
                }
            }
            Event::CellSizeQuery if owner => {
                if let Some(cell) = self.context.cell_pixels {
                    self.responses
                        .push(format!("\x1b[6;{};{}t", cell.height(), cell.width()));
                }
            }
            Event::ColorSchemeQuery if owner => {
                if let Some(appearance) = self.context.appearance {
                    self.responses.push(appearance.report().into());
                }
            }
            Event::Title {
                title,
                ignored_control,
            } => self.metadata.set_title(title, ignored_control),
            Event::ResetTitle => self.metadata.set_title(String::new(), false),
            Event::CwdUri(uri) => self.metadata.set_cwd_uri(&uri),
            Event::CwdPath(path) => self.metadata.set_cwd_path(&path),
            Event::Progress { state, percent } => self.metadata.set_progress(state, percent),
            Event::ProgressHint(active) => self.metadata.set_progress_hint(active),
            Event::ClipboardStore(_, text) => self.metadata.set_clipboard(text),
            Event::TerminalReset => self.metadata = Metadata::default(),
            Event::ResourceLimit => self.responses.overflow = true,
            // No OS clipboard/window/process service is invoked by this state library.
            _ => (),
        }
    }
}
