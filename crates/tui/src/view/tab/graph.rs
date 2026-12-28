//! Local graph screen. The management socket remains the only owner of reads.
use std::fmt::Write as _;
mod forms;
mod layout;
mod window;
use super::*;
use crate::input::scrollback::{DrawEpoch, MouseKind};
use crate::screen::{Size, position};
use layout::{Layout, NODE_H, NODE_W, Point, clipped_segment, safe_label};
use sodashitsu_protocol::graph::{GraphScreen, PaneKind};

fn apply_graph_form_reply(
    form: &mut forms::Form,
    id: u32,
    result: Result<String, String>,
    first: &mut bool,
) -> Option<forms::Command> {
    if form.pending_id() != Some(id) {
        return None;
    }
    *first = true;
    form.reply(id, result)
}

fn connection_ports(source: Point, destination: Point, row: i32) -> (Point, Point, char) {
    let overlap_left = (source.x + 1).max(destination.x + 1);
    let overlap_right = (source.x + NODE_W - 2).min(destination.x + NODE_W - 2);
    let overlap = source.x < destination.x + NODE_W && destination.x < source.x + NODE_W;
    let separated_y = source.y + NODE_H < destination.y || destination.y + NODE_H < source.y;
    if overlap && separated_y {
        // Give links and fork origins distinct columns where the overlapping
        // interior permits it; both ports then remain outside the node boxes.
        let x = (overlap_left + row - 2).min(overlap_right);
        let (source_x, destination_x) = if overlap_left > overlap_right {
            (source.x + row, destination.x + row)
        } else if overlap_left == overlap_right && row == 3 {
            let other = |left: i32| if left + 1 == x { left + 2 } else { left + 1 };
            (other(source.x), other(destination.x))
        } else {
            (x, x)
        };
        return if destination.y > source.y {
            (
                Point {
                    x: source_x,
                    y: source.y + NODE_H,
                },
                Point {
                    x: destination_x,
                    y: destination.y - 1,
                },
                'v',
            )
        } else {
            (
                Point {
                    x: source_x,
                    y: source.y - 1,
                },
                Point {
                    x: destination_x,
                    y: destination.y + NODE_H,
                },
                '^',
            )
        };
    }
    if destination.x < source.x {
        (
            Point {
                x: source.x - 1,
                y: source.y + row,
            },
            Point {
                x: destination.x + NODE_W,
                y: destination.y + row,
            },
            '<',
        )
    } else {
        (
            Point {
                x: source.x + NODE_W,
                y: source.y + row,
            },
            Point {
                x: destination.x - 1,
                y: destination.y + row,
            },
            '>',
        )
    }
}

fn connection_segments(a: Point, b: Point, arrow: char) -> [(Point, Point); 3] {
    if matches!(arrow, '^' | 'v') {
        let mid = (a.y + b.y) / 2;
        [
            (a, Point { x: a.x, y: mid }),
            (Point { x: a.x, y: mid }, Point { x: b.x, y: mid }),
            (Point { x: b.x, y: mid }, b),
        ]
    } else {
        let mid = (a.x + b.x) / 2;
        [
            (a, Point { x: mid, y: a.y }),
            (Point { x: mid, y: a.y }, Point { x: mid, y: b.y }),
            (Point { x: mid, y: b.y }, b),
        ]
    }
}

struct GraphView {
    layout: Layout,
    tag: Option<Uuid>,
    nodes: Vec<(Uuid, Point)>,
    tags: Vec<(Uuid, usize, usize)>,
    epoch: Option<DrawEpoch>,
    previous_epoch: Option<DrawEpoch>,
    notice: String,
    open: Option<Uuid>,
    open_form: Option<u8>,
    open_tools_panel: Option<crate::input::ToolsPanelKind>,
}
impl GraphView {
    fn new() -> Self {
        Self {
            layout: Layout::default(),
            tag: None,
            nodes: vec![],
            tags: vec![],
            epoch: None,
            previous_epoch: None,
            notice: String::new(),
            open: None,
            open_form: None,
            open_tools_panel: None,
        }
    }
    fn key(&mut self, key: GraphKey, graph: Option<&GraphScreen>, size: Size) -> (bool, bool) {
        if matches!(key, GraphKey::Cancel) {
            if self.layout.selected.take().is_some() || self.tag.take().is_some() {
                return (false, false);
            }
            return (true, false);
        }
        if size.columns < 27 || size.rows < 11 {
            return (false, false);
        }
        let GraphKey::Key(key) = key else {
            return (false, false);
        };
        let ids: Vec<_> = graph
            .into_iter()
            .flat_map(|g| g.panes.iter().map(|p| p.pane_id))
            .collect();
        match key.as_slice() {
            b"\t" | b"\x1b[Z" if !ids.is_empty() => {
                let current = self
                    .layout
                    .selected
                    .and_then(|id| ids.iter().position(|v| *v == id));
                let index = if key == b"\t" {
                    current.map_or(0, |i| (i + 1) % ids.len())
                } else {
                    current.map_or(ids.len() - 1, |i| (i + ids.len() - 1) % ids.len())
                };
                self.layout.selected = Some(ids[index]);
            }
            b"\x1b[A" | b"\x1bOA" => self.layout.move_by(0, -1),
            b"\x1b[B" | b"\x1bOB" => self.layout.move_by(0, 1),
            b"\x1b[C" | b"\x1bOC" => self.layout.move_by(2, 0),
            b"\x1b[D" | b"\x1bOD" => self.layout.move_by(-2, 0),
            b"t" => {
                let mut tags = Vec::new();
                for pane in graph.into_iter().flat_map(|g| &g.panes) {
                    if !tags.contains(&pane.tab_id) {
                        tags.push(pane.tab_id);
                    }
                }
                self.tag = if tags.is_empty() {
                    None
                } else {
                    Some(
                        tags[self
                            .tag
                            .and_then(|id| tags.iter().position(|v| *v == id))
                            .map_or(0, |i| (i + 1) % tags.len())],
                    )
                };
                self.layout.selected = None;
            }
            b"0" => self.layout.reset(),
            b"r" => return (false, true),
            b"\r" | b"\n" => self.open = self.layout.selected,
            b"p" | b"l" | b"a" => self.open_form = key.first().copied(),
            _ => (),
        }
        (false, false)
    }
    fn mouse(&mut self, mouse: crate::input::scrollback::OuterMouse, size: Size) {
        let carried_drag =
            self.layout.dragging() && matches!(mouse.kind, MouseKind::Move | MouseKind::Up);
        let (sidebar, main, _) = crate::tab_layout::chrome_regions(size);
        let x_off = main.column;
        let y_off = main.row;
        let columns = main.width.min(240);
        let rows = main.height.min(83);
        if (self.epoch != Some(mouse.epoch) && !carried_drag) || columns < 27 || rows < 11
        {
            return;
        }
        // Sidebar clicks while in GraphView: switcher (`端末`/`状況`/`その他 ▾`) and `«`/`»` collapse.
        if mouse.kind == MouseKind::Down
            && mouse.button == 0
            && let Some(sb) = sidebar
            && let Some(hit) = crate::screen::sidebar_switcher_hit(sb, mouse.x, mouse.y)
        {
            match hit {
                crate::screen::SidebarHit::ScreenTerminal => {
                    self.open_form = Some(0x1b);
                }
                crate::screen::SidebarHit::ScreenMonitor => {
                    self.open_tools_panel = Some(crate::input::ToolsPanelKind::Usage);
                    self.open_form = Some(0x1b);
                }
                crate::screen::SidebarHit::ScreenSchedule => {
                    self.open_tools_panel = Some(crate::input::ToolsPanelKind::Connections);
                    self.open_form = Some(0x1b);
                }
                crate::screen::SidebarHit::Collapse => {
                    let _ = crate::screen::toggle_sidebar();
                }
                _ => {}
            }
            return;
        }
        if mouse.x < x_off || mouse.y < y_off {
            return;
        }
        let lx = mouse.x - x_off;
        let ly = mouse.y - y_off;
        let point = Point {
            x: lx.min(i32::MAX as usize) as i32,
            y: ly.min(i32::MAX as usize) as i32,
        };
        match mouse.kind {
            MouseKind::Down if mouse.button == 0 => {
                if ly == 0 && lx >= columns.saturating_sub(18) {
                    let offset = lx - columns.saturating_sub(18);
                    self.open_form = match offset {
                        0..=2 => Some(b'p'),
                        4..=6 => Some(b'l'),
                        8..=10 => Some(b'a'),
                        _ => None,
                    };
                    return;
                }
                if let Some((id, _, _)) = self
                    .tags
                    .iter()
                    .find(|(_, x, w)| ly == 2 && lx >= *x && lx < *x + *w)
                {
                    self.tag = if self.tag == Some(*id) {
                        None
                    } else {
                        Some(*id)
                    };
                    self.layout.selected = None;
                    return;
                }
                if ly < 3
                    || ly >= rows.saturating_sub(1)
                    || lx >= columns
                {
                    return;
                }
                let target = self
                    .nodes
                    .iter()
                    .rev()
                    .find(|(_, p)| {
                        point.x >= p.x
                            && point.x < p.x + NODE_W
                            && point.y >= p.y
                            && point.y < p.y + NODE_H
                    })
                    .map(|(id, _)| *id);
                self.layout.begin(target, point);
            }
            MouseKind::Move => {
                self.layout.drag(point, false);
            }
            MouseKind::Up if mouse.button == 0 => {
                self.open = self.layout.drag(point, true);
            }
            MouseKind::Wheel => self
                .layout
                .move_by(0, if mouse.button == 64 { 2 } else { -2 }),
            _ => (),
        }
    }
    fn frame(
        &mut self,
        size: Size,
        graph: Option<&GraphScreen>,
        metadata: &sodashitsu_domain::SessionDocument,
        fresh: bool,
        cursor: CursorMode,
    ) -> String {
        let (sidebar, main, _) = crate::tab_layout::chrome_regions(size);
        let x_off = main.column;
        let y_off = main.row;
        let columns = main.width.min(240);
        let rows = main.height.min(83);
        let pal = crate::screen::current_palette();
        let mut out = String::with_capacity(size.columns * size.rows * 2);
        if matches!(cursor, CursorMode::Terminal) {
            out.push_str("\x1b[?25l");
        }
        // Keep left sidebar visible with `グラフ` highlighted (TS `TuiApp.ts:1765-1766`).
        crate::screen::set_active_screen(1);
        if let Some(sb) = sidebar {
            let ws_list: Vec<(Uuid, String)> = metadata
                .snapshot()
                .workspaces
                .iter()
                .map(|w| (w.id, w.label.clone()))
                .collect();
            let active_ws = ws_list.first().map(|(id, _)| *id).unwrap_or_else(Uuid::nil);
            let ag_list: Vec<(Uuid, String)> = graph
                .map(|g| {
                    g.panes
                        .iter()
                        .filter(|p| p.agent.is_some())
                        .map(|p| (p.pane_id, p.pane_id.to_string()[..8].to_owned()))
                        .collect()
                })
                .unwrap_or_default();
            let empty_map = std::collections::BTreeMap::new();
            crate::screen::paint_sidebar(
                &mut out,
                sb,
                &ws_list,
                active_ws,
                &ag_list,
                self.layout.selected,
                &[],
                &empty_map,
                &empty_map,
            );
        }
        // Clear ONLY the right-side main paneArea so sidebar & tab bar remain untouched.
        let blank_row = " ".repeat(columns);
        let _ = write!(out, "\x1b[0m{}{}", pal.bg, pal.fg);
        for r in 0..rows {
            position(&mut out, x_off, y_off + r);
            out.push_str(&blank_row);
        }
        position(&mut out, x_off, y_off);
        let _ = write!(
            out,
            "{}{}\x1b[1m 操舵室 \x1b[22m{}{} グラフ",
            pal.accent_bg, pal.fg, pal.bg, pal.fg
        );
        self.nodes.clear();
        self.tags.clear();
        if columns < 27 || rows < 11 {
            position(&mut out, x_off, y_off + 1);
            out.push_str(&safe_label(
                "Graph requires 27 columns and 11 rows; Esc closes",
                columns,
            ));
            self.layout.invalidate();
            return out;
        }
        position(&mut out, x_off + columns.saturating_sub(18), y_off);
        let _ = write!(out, "{}{}[p] [l] [a]{}", pal.menu_bg, pal.accent_fg, pal.bg);
        let status = if graph.is_none() {
            "読み込み中..."
        } else if fresh {
            "同期済み"
        } else {
            "再同期中 (操作無効)"
        };
        let paused = graph.map_or("", |g| if g.paused { " · 一時停止" } else { " · 稼働中" });
        let counts = graph
            .map(|g| format!(" · {}ノード / {}線", g.panes.len(), g.links.len()))
            .unwrap_or_default();
        position(&mut out, x_off, y_off + 1);
        let _ = write!(
            out,
            "{}{}{}",
            pal.bg,
            pal.idle_fg,
            safe_label(&format!(" {status}{paused}{counts}  {}", self.notice), columns)
        );
        let Some(graph) = graph else {
            return out;
        };
        let ids: Vec<_> = graph.panes.iter().map(|p| p.pane_id).collect();
        self.layout.sync(&ids, columns, rows);
        let mut x = 0;
        for pane in &graph.panes {
            if self.tags.iter().any(|(id, _, _)| *id == pane.tab_id) {
                continue;
            }
            let label = metadata
                .snapshot()
                .workspaces
                .iter()
                .find(|w| w.id == pane.workspace_id)
                .and_then(|w| w.tabs.iter().find(|t| t.id == pane.tab_id))
                .map(|t| t.label.as_str())
                .unwrap_or("syncing");
            let text = format!(
                "[{}:{}]",
                safe_label(label, 10),
                &pane.tab_id.to_string()[..8]
            );
            let text = safe_label(&text, columns.saturating_sub(x));
            let width = unicode_width::UnicodeWidthStr::width(text.as_str());
            if width < 3 {
                break;
            }
            position(&mut out, x_off + x, y_off + 2);
            if self.tag == Some(pane.tab_id) {
                let _ = write!(out, "{}{}\x1b[1m{text}\x1b[22m{}", pal.accent_bg, pal.fg, pal.bg);
            } else {
                let _ = write!(out, "{}{}{text}{}", pal.menu_bg, pal.idle_fg, pal.bg);
            }
            self.tags.push((pane.tab_id, x, width));
            x += width + 1;
        }
        let canvas_h = rows - 4;
        // Bitmask orthogonal edge grid (1=N, 2=S, 4=W, 8=E) for clean Unicode box junctions.
        let mut edge_mask = vec![vec![0u8; columns]; canvas_h];
        let mut overlay_ch = vec![vec![' '; columns]; canvas_h];
        let node_pos = |id: Uuid| {
            self.layout.positions.get(&id).map(|p| Point {
                x: p.x.saturating_add(self.layout.pan.x),
                y: p.y.saturating_add(self.layout.pan.y),
            })
        };
        let mask_char = |m: u8| -> char {
            match m {
                0 => ' ',
                1 | 2 | 3 => '│',
                4 | 8 | 12 => '─',
                9 => '└',
                10 => '┌',
                5 => '┘',
                6 => '┐',
                11 => '├',
                13 => '┴',
                7 => '┤',
                14 => '┬',
                _ => '┼',
            }
        };
        let unicode_arrow = |a: char| -> char {
            match a {
                '>' => '▶',
                '<' => '◀',
                '^' => '▲',
                'v' => '▼',
                other => other,
            }
        };
        for link in &graph.links {
            let (Some(a), Some(b)) = (node_pos(link.from), node_pos(link.to)) else {
                continue;
            };
            let (a, b, arrow) = connection_ports(a, b, 2);
            for (p, q) in connection_segments(a, b, arrow) {
                if p == q {
                    continue;
                }
                let seg = clipped_segment(p, q, columns, canvas_h);
                let vertical = p.x == q.x;
                for c in seg {
                    edge_mask[c.y as usize][c.x as usize] |= if vertical { 3 } else { 12 };
                }
            }
            if b.x >= 0 && b.x < columns as i32 && b.y >= 0 && b.y < canvas_h as i32 {
                overlay_ch[b.y as usize][b.x as usize] = unicode_arrow(arrow);
            }
        }
        for origin in &graph.origins {
            let (Some(a), Some(b)) = (
                node_pos(origin.source_pane_id),
                node_pos(origin.child_pane_id),
            ) else {
                continue;
            };
            let (a, b, arrow) = connection_ports(a, b, 3);
            for (p, q) in connection_segments(a, b, arrow) {
                for c in clipped_segment(p, q, columns, canvas_h) {
                    if edge_mask[c.y as usize][c.x as usize] == 0
                        && overlay_ch[c.y as usize][c.x as usize] == ' '
                    {
                        overlay_ch[c.y as usize][c.x as usize] = '·';
                    }
                }
            }
            if b.x >= 0 && b.x < columns as i32 && b.y >= 0 && b.y < canvas_h as i32 {
                overlay_ch[b.y as usize][b.x as usize] = unicode_arrow(arrow);
            }
        }
        // Paint edges in accent color
        let _ = write!(out, "{}{}", pal.bg, pal.accent_fg);
        for y in 0..canvas_h {
            position(&mut out, x_off, y_off + y + 3);
            for x in 0..columns {
                let ch = if overlay_ch[y][x] != ' ' {
                    overlay_ch[y][x]
                } else {
                    mask_char(edge_mask[y][x])
                };
                out.push(ch);
            }
        }
        for link in &graph.links {
            if let Some(p) = node_pos(link.from) {
                let x = p.x + NODE_W;
                let y = p.y + 1;
                if x >= 0 && x < columns as i32 && y >= 0 && y < canvas_h as i32 {
                    position(&mut out, x_off + x as usize, y_off + y as usize + 3);
                    let kind_jp = match link.kind {
                        sodashitsu_protocol::graph::LinkKind::Trigger => "指示",
                        sodashitsu_protocol::graph::LinkKind::Supervise => "監督",
                        sodashitsu_protocol::graph::LinkKind::Approval => "承認",
                    };
                    let _ = write!(
                        out,
                        "{}{}{}",
                        pal.bg,
                        pal.idle_fg,
                        safe_label(
                            &format!("{kind_jp} {}/{}", link.used, link.limit),
                            columns - x as usize,
                        )
                    );
                }
            }
        }
        for origin in &graph.origins {
            if let Some(p) = node_pos(origin.source_pane_id) {
                let x = p.x + NODE_W;
                let y = p.y;
                if x >= 0 && x < columns as i32 && y >= 0 && y < canvas_h as i32 {
                    position(&mut out, x_off + x as usize, y_off + y as usize + 3);
                    let _ = write!(
                        out,
                        "{}{}{}",
                        pal.bg,
                        pal.idle_fg,
                        safe_label("fork", columns - x as usize)
                    );
                }
            }
        }
        // Paint themed Unicode node boxes (`┌─┐│└┘`) + state glyphs
        for pane in &graph.panes {
            let Some(p) = node_pos(pane.pane_id) else {
                continue;
            };
            if p.x < 0 || p.y < 0 || p.x + NODE_W > columns as i32 || p.y + NODE_H > canvas_h as i32
            {
                continue;
            }
            let (nx, ny) = (x_off + p.x as usize, y_off + p.y as usize + 3);
            let selected =
                self.layout.selected == Some(pane.pane_id) || self.tag == Some(pane.tab_id);
            let border_fg = if selected {
                pal.working_fg
            } else {
                pal.border_fg
            };
            let bold_on = if selected { "\x1b[1m" } else { "" };
            let bold_off = if selected { "\x1b[22m" } else { "" };
            position(&mut out, nx, ny);
            let _ = write!(out, "{}{}{bold_on}┌{}┐{bold_off}", pal.menu_bg, border_fg, "─".repeat(22));
            for dy in 1..4 {
                position(&mut out, nx, ny + dy);
                let _ = write!(out, "{}{}{bold_on}│{}│{bold_off}", pal.menu_bg, border_fg, " ".repeat(22));
            }
            position(&mut out, nx, ny + 4);
            let _ = write!(out, "{}{}{bold_on}└{}┘{bold_off}", pal.menu_bg, border_fg, "─".repeat(22));
            self.nodes
                .push((pane.pane_id, Point { x: p.x, y: p.y + 3 }));
        }
        for pane in &graph.panes {
            let Some((_, p)) = self.nodes.iter().find(|(id, _)| *id == pane.pane_id) else {
                continue;
            };
            let joined = metadata
                .snapshot()
                .workspaces
                .iter()
                .find(|w| w.id == pane.workspace_id)
                .and_then(|w| {
                    w.tabs.iter().find(|t| t.id == pane.tab_id).and_then(|t| {
                        t.panes
                            .iter()
                            .find(|p| p.id == pane.pane_id)
                            .map(|p| (&w.label, &t.label, p.label.as_deref()))
                    })
                });
            let label = match joined.as_ref() {
                Some((_, _, Some(label))) => *label,
                Some(_) if pane.kind == PaneKind::App => "app",
                Some(_) => "terminal",
                None => "syncing",
            };
            let selected =
                self.layout.selected == Some(pane.pane_id) || self.tag == Some(pane.tab_id);
            let state = if pane.agent.is_some() {
                crate::screen::AgentDisplayState::Working
            } else if pane.run_id.is_some() {
                crate::screen::AgentDisplayState::Idle
            } else {
                crate::screen::AgentDisplayState::Unknown
            };
            let glyph = crate::screen::agent_state_glyph(
                state,
                crate::screen::current_spinner_frame(),
            );
            let glyph_fg = crate::screen::agent_state_color(&pal, state);
            let mut agent = pane
                .agent
                .map(|a| match a {
                    sodashitsu_protocol::graph::Agent::Claude => "Claude".to_owned(),
                    sodashitsu_protocol::graph::Agent::Codex => "Codex".to_owned(),
                    sodashitsu_protocol::graph::Agent::Copilot => "Copilot".to_owned(),
                    sodashitsu_protocol::graph::Agent::Agy => "Antigravity".to_owned(),
                    sodashitsu_protocol::graph::Agent::Muse => "Muse".to_owned(),
                })
                .unwrap_or_else(|| {
                    if pane.kind == PaneKind::App {
                        "app".into()
                    } else if pane.run_id.is_some() {
                        "terminal".into()
                    } else {
                        "stopped".into()
                    }
                });
            if let Some(children) = &pane.subagents {
                agent.push_str(&format!(
                    " ⤷{}{}",
                    children.count,
                    if children.count_incomplete { "+" } else { "" }
                ));
            }
            // Row 1 inside node: state glyph + pane name
            position(&mut out, x_off + p.x as usize + 1, y_off + p.y as usize + 1);
            let _ = write!(
                out,
                "{}{}{glyph} {}{}{}",
                pal.menu_bg,
                glyph_fg,
                if selected { pal.fg } else { pal.fg },
                if selected { "\x1b[1m" } else { "" },
                safe_label(label, 20),
            );
            out.push_str("\x1b[22m");
            // Row 2 inside node: agent kind + subagent count
            position(&mut out, x_off + p.x as usize + 1, y_off + p.y as usize + 2);
            let _ = write!(
                out,
                "{}{}{}",
                pal.menu_bg,
                pal.idle_fg,
                safe_label(&format!("{} {}", &pane.pane_id.to_string()[..8], agent), 22)
            );
            // Row 3 inside node: workspace / tab context
            let context = joined
                .map(|(w, t, _)| format!("{w} / {t}"))
                .unwrap_or_else(|| "syncing".into());
            let row3 = match pane.named_agent {
                Some(named) => format!("{} {} {context}", named.kind.as_str(), named.name.as_str()),
                None => context,
            };
            position(&mut out, x_off + p.x as usize + 1, y_off + p.y as usize + 3);
            let _ = write!(
                out,
                "{}{}{}",
                pal.menu_bg,
                pal.idle_fg,
                safe_label(&row3, 22)
            );
        }
        let detail = self
            .layout
            .selected
            .and_then(|id| graph.links.iter().find(|l| l.from == id || l.to == id))
            .map(|l| {
                let kind_jp = match l.kind {
                    sodashitsu_protocol::graph::LinkKind::Trigger => "指示",
                    sodashitsu_protocol::graph::LinkKind::Supervise => "監督",
                    sodashitsu_protocol::graph::LinkKind::Approval => "承認",
                };
                format!(
                    "{kind_jp} {}▶{} {}/{}{}",
                    &l.from.to_string()[..8],
                    &l.to.to_string()[..8],
                    l.used,
                    l.limit,
                    if l.paused { " 停止" } else { "" }
                )
            })
            .unwrap_or_else(|| {
                format!(
                    "{}ノード {}線 / fork {}",
                    graph.panes.len(),
                    graph.links.len(),
                    graph.origins.len()
                )
            });
        position(&mut out, x_off, y_off + rows - 1);
        let _ = write!(
            out,
            "{}{}{}\x1b[0m",
            pal.menu_bg,
            pal.idle_fg,
            safe_label(
                &format!(" {detail} │ Enter:端末 Tab:選択 t:タグ 矢印:移動 r:更新 0:リセット p:停止 l:連携 a:追加 Esc:閉じる"),
                columns
            )
        );
        if out.len() > 256 * 1024 {
            self.nodes.clear();
            self.tags.clear();
            self.layout.invalidate();
            self.epoch = None;
            self.previous_epoch = None;
            return clear_and_heading(size, "Graph frame too large", cursor);
        }
        out
    }
}

pub(super) enum GraphOutcome {
    Exit(Exit),
    ResumeTab,
    Done,
    OpenTools(crate::input::ToolsPanelKind),
}

impl Viewer<'_> {
    pub(super) async fn show_graph(&mut self) -> Result<Option<Exit>, Error> {
        self.connection.graph_begin()?;
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        self.run_overlay_loop(super::tools_panel::OverlayScreen::Graph)
            .await
    }

    pub(super) async fn run_graph_paused(&mut self) -> Result<GraphOutcome, Error> {
        crate::screen::set_active_screen(1);
        self.connection.graph_watch().await?;
        let mut view = GraphView::new();
        let mut form: Option<forms::Form> = None;
        let mut first = true;
        let mut last_size: Option<Size> = None;
        let mut heartbeat = overlay_heartbeat();
        let mut poll = interval_at(
            Instant::now() + Duration::from_secs(3),
            Duration::from_secs(3),
        );
        poll.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            self.connection.graph_progress().await?;
            while let Some(reply) = self.connection.graph_form_reply() {
                if let Some(form) = form.as_mut() {
                    if let Some(command) =
                        apply_graph_form_reply(form, reply.id, reply.result, &mut first)
                    {
                        self.send_graph_form(form, command).await;
                    }
                }
            }
            if let Some(form) = form.as_mut() {
                if let Some(command) = form.poll() {
                    self.send_graph_form(form, command).await;
                }
            }
            let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
            for key in std::mem::take(&mut self.signals.graph_keys) {
                if let Some(active) = form.as_mut() {
                    let channel = self.connection.graph_channel();
                    let fresh = size.columns >= 27
                        && size.rows >= 11
                        && channel.fresh(Instant::now())
                        && channel
                            .screen
                            .as_ref()
                            .is_some_and(|s| active.settings_current(s.revision));
                    let (close, command, fence) = active.key(key, fresh);
                    if active.take_forget_finished() {
                        self.connection.graph_forget_finished_operation();
                    }
                    if let Some(command) = command {
                        self.send_graph_form(active, command).await;
                    }
                    if close {
                        if let Some(id) = active.pending_id() {
                            self.connection.graph_form_cancel_unsent(id);
                        }
                        form = None;
                    }
                    if fence {
                        first = true;
                        break;
                    }
                    continue;
                }
                let mut close = false;
                if let GraphKey::Mouse(mouse) = key {
                    view.mouse(mouse, size);
                    if view.open_form == Some(0x1b) {
                        view.open_form = None;
                        close = true;
                    }
                } else {
                    let (key_close, refresh) =
                        view.key(key, self.connection.graph_channel().screen.as_ref(), size);
                    if refresh {
                        self.connection.graph_refresh().await?;
                    }
                    close = key_close;
                }
                if close {
                    if self.connection.graph_end().is_err() {
                        view.notice = "Original tab unavailable; graph remains open".into();
                        continue;
                    }
                    // Return to graph mode while outstanding read/watch replies drain.
                    self.connection.graph_begin()?;
                    let deadline = Instant::now() + Duration::from_secs(4);
                    loop {
                        self.connection.graph_unwatch().await?;
                        self.connection.graph_expire()?;
                        let channel = self.connection.graph_channel();
                        if channel.watch_pending.is_none()
                            && channel.read_pending.is_none()
                            && channel.unwatch_pending.is_none()
                            && channel.watch.is_none()
                        {
                            break;
                        }
                        tokio::select! {
                            _ = sleep_until(deadline) => return Err(connection::Error::Transport.into()),
                            _ = expiry(self.connection.graph_deadline()) => self.connection.graph_expire()?,
                            event = self.paused_overlay_event(&mut heartbeat) => if let OverlayEvent::Exit(exit) = event? { return Ok(GraphOutcome::Exit(exit)); },
                        }
                    }
                    self.signals.graph_keys.clear();
                    if self.connection.graph_end().is_err() {
                        view.notice = "Original tab unavailable; graph remains open".into();
                        self.connection.graph_watch().await?;
                        continue;
                    }
                    if let Some(kind) = view.open_tools_panel.take() {
                        return Ok(GraphOutcome::OpenTools(kind));
                    }
                    crate::screen::set_active_screen(0);
                    return Ok(GraphOutcome::ResumeTab);
                }
                if let Some(key) = view.open_form.take() {
                    let channel = self.connection.graph_channel();
                    if channel.fresh(Instant::now()) && size.columns >= 27 && size.rows >= 11 {
                        if let Some(screen) = channel.screen.as_ref() {
                            let (mut active, command) = forms::Form::open(
                                key,
                                screen,
                                self.connection.graph_metadata(),
                                self.connection.graph_tracked_operation(),
                            );
                            if let Some(command) = command {
                                self.send_graph_form(&mut active, command).await;
                            } else if key == b'p' {
                                // 1-key global pause/resume toggle (matches Herdr/TS behavior).
                                let (close, cmd, _) = active.key(GraphKey::Key(b"\r".to_vec()), true);
                                if let Some(cmd) = cmd {
                                    self.send_graph_form(&mut active, cmd).await;
                                }
                                if close {
                                    first = true;
                                    break;
                                }
                            }
                            form = Some(active);
                        }
                    } else {
                        view.notice = "Graph is stale; refresh before editing".into();
                    }
                    first = true;
                    break;
                }
            }
            if let Some(id) = view.open.take() {
                let target = window::pane_target(self, id);
                let outcome = self.graph_window(id, &mut heartbeat).await?;
                view.layout.invalidate();
                view.epoch = None;
                view.previous_epoch = None;
                match outcome {
                    window::Outcome::Exit(exit) => return Ok(GraphOutcome::Exit(exit)),
                    window::Outcome::Back(reason) => {
                        view.notice = reason.into();
                        first = true;
                    }
                    window::Outcome::ToTab => {
                        let Some((scope, expected)) = target else {
                            view.notice = "Pane changed".into();
                            first = true;
                            continue;
                        };
                        let endpoint = self.endpoint;
                        let session = self.session;
                        let connect = endpoint.connect_tab(scope.tab, session);
                        tokio::pin!(connect);
                        let next = loop {
                            tokio::select! {
                                event = self.paused_overlay_event(&mut heartbeat) => if let OverlayEvent::Exit(exit) = event? { return Ok(GraphOutcome::Exit(exit)); },
                                result = &mut connect => break result,
                            }
                        };
                        let Ok(mut next) = next else {
                            view.notice = "Target tab unavailable".into();
                            first = true;
                            continue;
                        };
                        if next.selection.scope != scope
                            || !next.targets().any(|current| current == expected)
                        {
                            view.notice = "Pane changed".into();
                            first = true;
                            continue;
                        }
                        next.initial_focus = expected.pane_id;
                        let deadline = Instant::now() + Duration::from_secs(4);
                        loop {
                            self.connection.graph_unwatch().await?;
                            self.connection.graph_expire()?;
                            let channel = self.connection.graph_channel();
                            if channel.watch_pending.is_none()
                                && channel.read_pending.is_none()
                                && channel.unwatch_pending.is_none()
                                && channel.watch.is_none()
                            {
                                break;
                            }
                            tokio::select! {
                                _ = sleep_until(deadline) => return Err(connection::Error::Transport.into()),
                                _ = expiry(self.connection.graph_deadline()) => self.connection.graph_expire()?,
                                event = self.paused_overlay_event(&mut heartbeat) => if let OverlayEvent::Exit(exit) = event? { return Ok(GraphOutcome::Exit(exit)); },
                            }
                        }
                        self.signals.graph_keys.clear();
                        self.signals.window_actions.clear();
                        crate::screen::set_active_screen(0);
                        if let Some(exit) = self.display_tab(next, false, false).await? {
                            return Ok(GraphOutcome::Exit(exit));
                        }
                        return Ok(GraphOutcome::Done);
                    }
                }
                continue;
            }
            if last_size != Some(size) {
                if last_size.is_some() {
                    view.layout.invalidate();
                    view.epoch = None;
                    view.previous_epoch = None;
                }
                last_size = Some(size);
            }
            let channel = self.connection.graph_channel();
            let mut frame = if let Some(form) = form.as_ref() {
                form.frame(size, self.cursor_mode)
            } else {
                view.frame(
                    size,
                    channel.screen.as_ref(),
                    self.connection.graph_metadata(),
                    channel.fresh(Instant::now()),
                    self.cursor_mode,
                )
            };
            if let (Some(sb), _, _) = crate::tab_layout::chrome_regions(size) {
                let waiting_panes: Vec<Uuid> = self
                    .connection
                    .visible_waiting_rows()
                    .iter()
                    .map(|r| r.target.pane_id)
                    .collect();
                let sidebar_panes = self.sidebar_pane_entries();
                let ws_states = self.workspace_agent_states(&waiting_panes);
                crate::screen::paint_sidebar(
                    &mut frame,
                    sb,
                    &self.connection.selection.workspaces,
                    self.connection.selection.scope.workspace,
                    &sidebar_panes,
                    self.active,
                    &waiting_panes,
                    self.connection.agent_display_states(),
                    &ws_states,
                );
            }
            let exit = if first {
                first = false;
                view.epoch = None;
                view.previous_epoch = None;
                let exit = self.write_overlay(&frame, Overlay::Graph).await?;
                self.signals.graph_keys.clear();
                exit
            } else {
                self.write(&frame, None).await?
            };
            if let Some(exit) = exit {
                return Ok(GraphOutcome::Exit(exit));
            }
            if view.epoch.is_none()
                && let Some(input) = self.signals.input.as_mut()
            {
                let epoch = input.next_draw_epoch().ok_or(connection::Error::Protocol)?;
                let pending = self
                    .terminal
                    .pending_input()
                    .map_err(|_| Error::TerminalIo)?;
                input.publish_mouse_frame(epoch, pending);
                view.previous_epoch = view.epoch;
                view.epoch = Some(epoch);
            }
            if !self.signals.graph_keys.is_empty() {
                continue;
            }
            tokio::select! {
                _ = poll.tick() => self.connection.graph_refresh().await?,
                _ = expiry(self.connection.graph_deadline()) => self.connection.graph_expire()?,
                event = self.paused_overlay_event(&mut heartbeat) => match event? {
                    OverlayEvent::Exit(exit) => return Ok(GraphOutcome::Exit(exit)),
                    OverlayEvent::Redraw => {
                        if let Ok(cur) = self.terminal.size() && last_size != Some(cur) {
                            view.layout.invalidate();
                            view.epoch = None;
                            view.previous_epoch = None;
                        }
                    }
                    OverlayEvent::WaitingChanged | OverlayEvent::Activity => (),
                },
            }
        }
    }

    async fn send_graph_form(&mut self, form: &mut forms::Form, command: forms::Command) {
        match self
            .connection
            .graph_form_request(command.method, command.params.clone())
            .await
        {
            Ok(id) => form.sent(id, &command),
            Err(_) => form.send_failed(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection() {
        let mut workspace =
            sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        workspace.label = "work".into();
        workspace.tabs[0].label = "tab".into();
        workspace.tabs[0].panes[0].label = Some("猫\u{202e}name".into());
        let workspace_id = workspace.id;
        let tab = workspace.tabs[0].id;
        let pane = workspace.tabs[0].panes[0].id;
        let metadata = sodashitsu_domain::SessionDocument::new(sodashitsu_domain::Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            groups: vec![],
            focus: None,
        })
        .unwrap();
        let value = json!({"revision":0,"paused":false,"panes":[{"workspace_id":workspace_id,"tab_id":tab,"pane_id":pane,"kind":"terminal","run_id":null,"agent":null,"subagents":null}],"links":[],"origins":[]});
        let graph = GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).unwrap();
        let mut view = GraphView::new();
        let size = Size {
            columns: 80,
            rows: 24,
        };
        let frame = view.frame(size, Some(&graph), &metadata, true, CursorMode::Terminal);
        assert!(frame.contains(&pane.to_string()[..8]));
        assert!(frame.contains("猫name"));
        assert!(!frame.contains('\u{202e}'));
        view.key(GraphKey::Key(vec![b'\t']), Some(&graph), size);
        assert_eq!(view.layout.selected, Some(pane));
        assert!(!view.key(GraphKey::Cancel, Some(&graph), size).0);
        assert!(view.key(GraphKey::Cancel, Some(&graph), size).0);
        let small = view.frame(
            Size {
                columns: 26,
                rows: 10,
            },
            Some(&graph),
            &metadata,
            true,
            CursorMode::Terminal,
        );
        assert!(small.contains("27 columns"));
        assert!(view.nodes.is_empty());
        let mut incomplete = graph.clone();
        incomplete.panes[0].workspace_id = Uuid::from_u128(700);
        let syncing = view.frame(
            size,
            Some(&incomplete),
            &metadata,
            true,
            CursorMode::Terminal,
        );
        assert!(syncing.contains("syncing"));
        assert!(!syncing.contains("猫name"));
    }
}

#[cfg(test)]
mod connection_render_tests {
    use super::*;
    use serde_json::json;

    // Interpret the cursor-positioning sequences used by frame(), including the
    // text written after the canvas, so assertions see the final visible cells.
    fn cells(frame: &str, columns: usize, rows: usize) -> Vec<Vec<char>> {
        let mut grid = vec![vec![' '; columns]; rows];
        let (mut x, mut y) = (0usize, 0usize);
        let mut chars = frame.chars();
        while let Some(ch) = chars.next() {
            if ch == '\x1b' {
                if chars.next() != Some('[') {
                    continue;
                }
                let mut params = String::new();
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        if c == 'H' {
                            let mut parts = params.split(';');
                            if let (Some(row), Some(col)) = (parts.next(), parts.next()) {
                                if let (Ok(row), Ok(col)) =
                                    (row.parse::<usize>(), col.parse::<usize>())
                                {
                                    y = row.saturating_sub(1);
                                    x = col.saturating_sub(1);
                                }
                            }
                        }
                        break;
                    }
                    params.push(c);
                }
            } else if !ch.is_control() {
                if y < rows && x < columns {
                    grid[y][x] = ch;
                }
                x += 1;
            }
        }
        grid
    }

    #[test]
    fn both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn() {
        let left = sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let right = sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let left_pane = left.tabs[0].panes[0].id;
        let right_pane = right.tabs[0].panes[0].id;
        let pane = |w: &sodashitsu_domain::Workspace| json!({"workspace_id":w.id,"tab_id":w.tabs[0].id,"pane_id":w.tabs[0].panes[0].id,"kind":"terminal","run_id":null,"agent":null,"subagents":null});
        let value = json!({"revision":0,"paused":false,"panes":[pane(&left),pane(&right)],"links":[{"id":Uuid::from_u128(800),"from":right_pane,"to":left_pane,"kind":"trigger","paused":false,"used":0,"limit":1}],"origins":[{"source_pane_id":right_pane,"child_pane_id":left_pane}]});
        let mut graph = GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).unwrap();
        let metadata = sodashitsu_domain::SessionDocument::new(sodashitsu_domain::Snapshot {
            saved_ms: 0,
            workspaces: vec![left, right],
            groups: vec![],
            focus: None,
        })
        .unwrap();
        let mut view = GraphView::new();
        view.layout
            .positions
            .insert(left_pane, Point { x: 2, y: 2 });
        view.layout
            .positions
            .insert(right_pane, Point { x: 32, y: 2 });
        let size = Size {
            columns: 80,
            rows: 24,
        };
        let rendered = cells(
            &view.frame(size, Some(&graph), &metadata, true, CursorMode::Terminal),
            80,
            24,
        );
        assert_eq!(rendered[7][25], '│');
        assert_eq!(&rendered[7][26..32], &['◀', '─', '─', '─', '─', '─']);
        assert_eq!(rendered[7][32], '│');
        assert_eq!(&rendered[8][26..32], &['◀', '·', '·', '·', '·', '·']);
        graph.links[0].from = left_pane;
        graph.links[0].to = right_pane;
        graph.origins[0].source_pane_id = left_pane;
        graph.origins[0].child_pane_id = right_pane;
        let rendered = cells(
            &view.frame(size, Some(&graph), &metadata, true, CursorMode::Terminal),
            80,
            24,
        );
        assert_eq!(&rendered[7][26..32], &['─', '─', '─', '─', '─', '▶']);
        assert_eq!(rendered[7][32], '│');
        assert_eq!(&rendered[8][26..32], &['·', '·', '·', '·', '·', '▶']);
    }

    #[test]
    fn vertically_separated_nodes_keep_both_routes_visible_in_final_cells() {
        let mut first =
            sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let mut second =
            sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        first.tabs[0].panes[0].label = Some("A long pane label covering the node interior".into());
        second.tabs[0].panes[0].label = Some("Another long label covering the destination".into());
        let from = first.tabs[0].panes[0].id;
        let to = second.tabs[0].panes[0].id;
        let pane = |w: &sodashitsu_domain::Workspace| json!({"workspace_id":w.id,"tab_id":w.tabs[0].id,"pane_id":w.tabs[0].panes[0].id,"kind":"terminal","run_id":null,"agent":null,"subagents":null});
        let value = json!({"revision":0,"paused":false,"panes":[pane(&first),pane(&second)],"links":[{"id":Uuid::from_u128(800),"from":from,"to":to,"kind":"trigger","paused":false,"used":0,"limit":1}],"origins":[{"source_pane_id":from,"child_pane_id":to}]});
        let graph = GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).unwrap();
        let metadata = sodashitsu_domain::SessionDocument::new(sodashitsu_domain::Snapshot {
            saved_ms: 0,
            workspaces: vec![first, second],
            groups: vec![],
            focus: None,
        })
        .unwrap();
        let size = Size {
            columns: 90,
            rows: 28,
        };
        for (source, destination, arrow) in [
            (Point { x: 2, y: 2 }, Point { x: 2, y: 10 }, '▼'),
            (Point { x: 2, y: 10 }, Point { x: 2, y: 2 }, '▲'),
            (Point { x: 2, y: 2 }, Point { x: 20, y: 10 }, '▼'),
            (Point { x: 2, y: 2 }, Point { x: 25, y: 10 }, '▼'),
        ] {
            let mut view = GraphView::new();
            view.layout.positions.insert(from, source);
            view.layout.positions.insert(to, destination);
            let rendered = cells(
                &view.frame(size, Some(&graph), &metadata, true, CursorMode::Terminal),
                90,
                28,
            );
            let mut no_edges = graph.clone();
            no_edges.links.clear();
            no_edges.origins.clear();
            let baseline = cells(
                &view.frame(size, Some(&no_edges), &metadata, true, CursorMode::Terminal),
                90,
                28,
            );
            for node in [source, destination] {
                for y in node.y..node.y + NODE_H {
                    for x in node.x..node.x + NODE_W {
                        assert_eq!(
                            rendered[(y + 3) as usize][x as usize],
                            baseline[(y + 3) as usize][x as usize],
                            "edge crossed node at {x},{y}"
                        );
                    }
                }
            }
            for (row, stroke) in [(2, '│'), (3, '·')] {
                let (start_y, end_y) = if arrow == '▼' {
                    (source.y + NODE_H, destination.y - 1)
                } else {
                    (source.y - 1, destination.y + NODE_H)
                };
                if destination.x == 25 {
                    assert_eq!(
                        rendered[(start_y + 3) as usize][(source.x + row) as usize],
                        stroke
                    );
                    assert_eq!(
                        rendered[(end_y + 3) as usize][(destination.x + row) as usize],
                        arrow
                    );
                    continue;
                }
                let x = (source.x.max(destination.x) + row - 1) as usize;
                for y in start_y.min(end_y)..=start_y.max(end_y) {
                    let expected = if y == end_y { arrow } else { stroke };
                    assert_eq!(rendered[(y + 3) as usize][x], expected, "route at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn visible_node_text_keeps_child_counts_and_distinguishes_apps() {
        let workspace =
            sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let pane = workspace.tabs[0].panes[0].id;
        let value = json!({"revision":0,"paused":false,"panes":[{"workspace_id":workspace.id,"tab_id":workspace.tabs[0].id,"pane_id":pane,"kind":"terminal","run_id":Uuid::from_u128(900),"agent":"claude","subagents":{"count":0,"count_incomplete":false}}],"links":[],"origins":[]});
        let mut graph = GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).unwrap();
        let metadata = sodashitsu_domain::SessionDocument::new(sodashitsu_domain::Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            groups: vec![],
            focus: None,
        })
        .unwrap();
        let mut view = GraphView::new();
        let size = Size {
            columns: 80,
            rows: 24,
        };
        let short = &pane.to_string()[..8];
        let frame = view.frame(size, Some(&graph), &metadata, true, CursorMode::Terminal);
        assert!(frame.contains(&format!("{short} Claude ⤷0")));
        let mut named_value = value.clone();
        named_value["panes"][0]["named_agent"] = json!({
            "id": Uuid::from_u128(901), "kind": "qwen", "name": "zed",
            "expires_at": 5000, "fresh_for_ms": 1000
        });
        let named_graph = GraphScreen::decode(&serde_json::to_vec(&named_value).unwrap()).unwrap();
        let frame = view.frame(
            size,
            Some(&named_graph),
            &metadata,
            true,
            CursorMode::Terminal,
        );
        assert!(frame.contains(&format!("{short} Claude ⤷0")));
        assert!(frame.contains("qwen zed"));
        graph.panes[0].subagents.as_mut().unwrap().count = 256;
        graph.panes[0].subagents.as_mut().unwrap().count_incomplete = true;
        let frame = view.frame(size, Some(&graph), &metadata, true, CursorMode::Terminal);
        assert!(frame.contains(&format!("{short} Claude ⤷256+")));
        graph.panes[0].kind = PaneKind::App;
        graph.panes[0].run_id = None;
        graph.panes[0].agent = None;
        graph.panes[0].subagents = None;
        let frame = view.frame(size, Some(&graph), &metadata, true, CursorMode::Terminal);
        assert!(frame.contains(&format!("{short} app")));
        assert!(!frame.contains(&format!("{short} stopped")));
        assert!(!frame.contains(" terminal"));
    }

    #[test]
    fn graph_node_drag_survives_epoch_advances_and_sidebar_switches_screens() {
        use crate::input::scrollback::{Modifiers as MouseModifiers, OuterMouse};
        let workspace =
            sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let pane = workspace.tabs[0].panes[0].id;
        let value = json!({"revision":0,"paused":false,"panes":[{"workspace_id":workspace.id,"tab_id":workspace.tabs[0].id,"pane_id":pane,"kind":"terminal","run_id":Uuid::from_u128(900),"agent":"claude","subagents":{"count":0,"count_incomplete":false}}],"links":[],"origins":[]});
        let graph = GraphScreen::decode(&serde_json::to_vec(&value).unwrap()).unwrap();
        let metadata = sodashitsu_domain::SessionDocument::new(sodashitsu_domain::Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            groups: vec![],
            focus: None,
        })
        .unwrap();
        let mut view = GraphView::new();
        let size = Size { columns: 100, rows: 30 };
        let _ = view.frame(size, Some(&graph), &metadata, true, CursorMode::Terminal);
        view.epoch = Some(DrawEpoch(1));

        let (sidebar, main, _) = crate::tab_layout::chrome_regions(size);
        let start_pos = view.layout.positions[&pane];
        let click_x = main.column + start_pos.x as usize + 2;
        let click_y = main.row + start_pos.y as usize + 4;

        // Press at epoch 1
        view.mouse(
            OuterMouse {
                kind: MouseKind::Down,
                button: 0,
                x: click_x,
                y: click_y,
                modifiers: MouseModifiers::default(),
                epoch: DrawEpoch(1),
            },
            size,
        );
        assert!(view.layout.dragging());

        // Advance view.epoch to 5 (simulating redraws/background updates) and keep dragging with epoch 1
        view.epoch = Some(DrawEpoch(5));
        view.mouse(
            OuterMouse {
                kind: MouseKind::Move,
                button: 0,
                x: click_x + 6,
                y: click_y + 3,
                modifiers: MouseModifiers::default(),
                epoch: DrawEpoch(1),
            },
            size,
        );
        view.mouse(
            OuterMouse {
                kind: MouseKind::Up,
                button: 0,
                x: click_x + 6,
                y: click_y + 3,
                modifiers: MouseModifiers::default(),
                epoch: DrawEpoch(1),
            },
            size,
        );
        assert!(!view.layout.dragging());
        assert_eq!(view.layout.positions[&pane].x, start_pos.x + 6);
        assert_eq!(view.layout.positions[&pane].y, start_pos.y + 3);

        // Sidebar clicks in GraphView: `状況` -> Usage, `他 ▾` -> Connections, `端末` -> close
        if let Some(sb) = sidebar {
            view.mouse(
                OuterMouse {
                    kind: MouseKind::Down,
                    button: 0,
                    x: sb.column + 13,
                    y: sb.row,
                    modifiers: MouseModifiers::default(),
                    epoch: DrawEpoch(5),
                },
                size,
            );
            assert_eq!(view.open_form, Some(0x1b));
            assert_eq!(view.open_tools_panel, Some(crate::input::ToolsPanelKind::Usage));

            view.open_form = None;
            view.open_tools_panel = None;
            view.mouse(
                OuterMouse {
                    kind: MouseKind::Down,
                    button: 0,
                    x: sb.column + 18,
                    y: sb.row,
                    modifiers: MouseModifiers::default(),
                    epoch: DrawEpoch(5),
                },
                size,
            );
            assert_eq!(view.open_form, Some(0x1b));
            assert_eq!(view.open_tools_panel, Some(crate::input::ToolsPanelKind::Connections));
        }
    }
}
