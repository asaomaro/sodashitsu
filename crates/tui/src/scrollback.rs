//! Bounded, projection-borrowing scrollback state. No terminal or snapshot is retained here.
pub(crate) use crate::projection::BufferKind;
use crate::projection::{RowKey, Snapshot};
use std::collections::VecDeque;

const MAX_ROWS: usize = 4096;
const MAX_COPY: usize = 64 * 1024;
const MAX_QUERY: usize = 256;
const SEARCH_CELLS: usize = 1_000_000;
const SEARCH_BYTES: usize = 4 * 1024 * 1024;
const STEP_CELLS: usize = 16_384;
const STEP_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CellPos {
    pub(crate) row: RowKey,
    pub(crate) col: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CellRange {
    pub(crate) from: CellPos,
    pub(crate) to: CellPos,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectionKind {
    Character,
    Line,
    Search,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectUnit {
    Character,
    Word,
    Line,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Forward,
    Backward,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MoveUnit {
    Character,
    Line,
    HalfPage,
    Page,
    Buffer,
    LineStart,
    LineNonBlank,
    LineEnd,
    Word,
    WordEnd,
    BigWord,
    BigWordEnd,
    Paragraph,
}
#[derive(Debug)]
pub(crate) enum BrowseCommand {
    Move {
        unit: MoveUnit,
        direction: Direction,
    },
    ScrollTo {
        top: usize,
    },
    StartSelection(SelectionKind),
    SelectRange {
        from: (usize, usize),
        to: (usize, usize),
        unit: SelectUnit,
    },
    Search(SearchCommand),
    Confirm,
    Cancel,
    Exit,
}
#[derive(Debug)]
pub(crate) enum SearchCommand {
    Start(Direction),
    Insert(String),
    Backspace,
    Clear,
    Repeat { reverse: bool },
}
#[derive(Debug)]
pub(crate) enum BrowseEffect {
    Unchanged,
    Redraw,
    Search(SearchJob),
    Copy(CopyCandidate),
    Exit,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SelectionProof {
    kind: SelectionKind,
    from: CellPos,
    to: CellPos,
    rows: Vec<RowKey>,
    cols: usize,
}
#[derive(Clone, Debug)]
pub(crate) struct CopyCandidate {
    pub(crate) text: String,
    pub(crate) proof: SelectionProof,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CopyError {
    Empty,
    Invalid,
    Limit,
}
#[derive(Clone, Debug)]
struct Selection {
    kind: SelectionKind,
    anchor: CellPos,
    end: CellPos,
    proof: Option<SelectionProof>,
    sequence: u64,
}
#[derive(Debug)]
pub(crate) struct Browse {
    top: RowKey,
    left: usize,
    cursor: CellPos,
    selection: Option<Selection>,
    draft: Option<(Direction, String)>,
    search: Option<(Direction, String)>,
    notice: &'static str,
    width: usize,
    height: usize,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct BrowseDraw<'a> {
    pub(crate) top: usize,
    pub(crate) left: usize,
    pub(crate) cursor: Option<(usize, usize)>,
    pub(crate) selection: Option<&'a SelectionProof>,
}
impl SelectionProof {
    pub(crate) fn kind(&self) -> SelectionKind {
        self.kind
    }
    pub(crate) fn row_range(&self, key: &RowKey) -> Option<std::ops::RangeInclusive<usize>> {
        let i = self.rows.iter().position(|k| k == key)?;
        let from = if i == 0 { self.from.col } else { 0 };
        let to = if i + 1 == self.rows.len() {
            self.to.col
        } else {
            self.cols - 1
        };
        Some(from..=to)
    }
}
// A bare native TAB is copied as one ordinary space. A TAB carrying
// combining characters remains content, just like a space with combining marks.
fn trailing_blank(text: &str) -> bool {
    text == " " || text == "\t"
}
fn index(snapshot: &Snapshot, key: &RowKey) -> Option<usize> {
    snapshot.buffer().lines.iter().position(|k| k == key)
}
fn pos(snapshot: &Snapshot, row: usize, col: usize) -> Option<CellPos> {
    let key = snapshot.buffer().lines.get(row)?;
    let r = snapshot.row(key)?;
    let col = col.min(snapshot.header.cols.saturating_sub(1));
    let width = r.columns().nth(col)?.0;
    Some(CellPos {
        row: key.clone(),
        col: if width == 0 {
            col.saturating_sub(1)
        } else {
            col
        },
    })
}
fn proof(
    snapshot: &Snapshot,
    kind: SelectionKind,
    a: &CellPos,
    b: &CellPos,
) -> Result<SelectionProof, CopyError> {
    let (ar, br) = (
        index(snapshot, &a.row).ok_or(CopyError::Invalid)?,
        index(snapshot, &b.row).ok_or(CopyError::Invalid)?,
    );
    let (mut from, mut to, first, last) = if (ar, a.col) <= (br, b.col) {
        (a.clone(), b.clone(), ar, br)
    } else {
        (b.clone(), a.clone(), br, ar)
    };
    if last - first + 1 > MAX_ROWS {
        return Err(CopyError::Limit);
    }
    if from.col >= snapshot.header.cols || to.col >= snapshot.header.cols {
        return Err(CopyError::Invalid);
    }
    if kind == SelectionKind::Line {
        from.col = 0;
        to.col = snapshot.header.cols - 1;
    } else if let Some((width, _)) = snapshot.row(&to.row).and_then(|r| r.columns().nth(to.col)) {
        to.col += width.saturating_sub(1);
    }
    Ok(SelectionProof {
        kind,
        from,
        to,
        rows: snapshot.buffer().lines[first..=last].to_vec(),
        cols: snapshot.header.cols,
    })
}
fn valid_proof(snapshot: &Snapshot, p: &SelectionProof) -> bool {
    if p.cols != snapshot.header.cols || p.rows.is_empty() || p.rows.len() > MAX_ROWS {
        return false;
    }
    let Some(start) = index(snapshot, &p.rows[0]) else {
        return false;
    };
    snapshot.buffer().lines.get(start..start + p.rows.len()) == Some(p.rows.as_slice())
        && p.from.row == p.rows[0]
        && p.to.row == *p.rows.last().unwrap()
        && p.from.col < p.cols
        && p.to.col < p.cols
}
impl Browse {
    pub(crate) fn open(
        snapshot: &Snapshot,
        top: usize,
        left: usize,
        width: usize,
        height: usize,
    ) -> Self {
        let lines = &snapshot.buffer().lines;
        let top = top.min(lines.len().saturating_sub(height.max(1)));
        let row = (snapshot.buffer().history + snapshot.buffer().cursor.1).min(lines.len() - 1);
        let cursor = pos(snapshot, row, snapshot.buffer().cursor.0).unwrap();
        let mut result = Self {
            top: lines[top].clone(),
            left,
            cursor,
            selection: None,
            draft: None,
            search: None,
            notice: "",
            width,
            height,
        };
        result.reconcile(snapshot, width, height);
        result
    }
    pub(crate) fn reconcile(&mut self, snapshot: &Snapshot, width: usize, height: usize) {
        self.width = width;
        self.height = height;
        let lines = &snapshot.buffer().lines;
        let top = index(snapshot, &self.top)
            .or_else(|| index(snapshot, &self.cursor.row))
            .unwrap_or_else(|| {
                self.notice = "閲覧位置が失われました";
                0
            })
            .min(lines.len().saturating_sub(height.max(1)));
        self.top = lines[top].clone();
        if index(snapshot, &self.cursor.row).is_none() {
            self.cursor = pos(snapshot, top, 0).unwrap();
        }
        self.cursor.col = self.cursor.col.min(snapshot.header.cols - 1);
        self.left = self
            .left
            .min(snapshot.header.cols.saturating_sub(width.max(1)));
        if self.selection.as_ref().is_some_and(|s| match &s.proof {
            Some(p) => !valid_proof(snapshot, p),
            None => s.sequence != snapshot.sequence(),
        }) {
            self.selection = None;
            self.notice = "選択が失われました";
        }
    }
    fn select(&mut self, snapshot: &Snapshot, kind: SelectionKind, a: CellPos, b: CellPos) {
        let p = proof(snapshot, kind, &a, &b);
        self.notice = if p == Err(CopyError::Limit) {
            "選択範囲の上限"
        } else {
            ""
        };
        self.selection = Some(Selection {
            kind,
            anchor: a,
            end: b,
            proof: p.ok(),
            sequence: snapshot.sequence(),
        });
    }
    pub(crate) fn apply(
        &mut self,
        snapshot: &Snapshot,
        width: usize,
        height: usize,
        command: BrowseCommand,
    ) -> BrowseEffect {
        self.reconcile(snapshot, width, height);
        match command {
            BrowseCommand::Exit => return BrowseEffect::Exit,
            BrowseCommand::Cancel => {
                if self.draft.take().is_none() && self.selection.take().is_none() {
                    return BrowseEffect::Exit;
                }
            }
            BrowseCommand::Confirm => {
                if let Some((dir, term)) = self.draft.take() {
                    if !term.is_empty() {
                        self.search = Some((dir, term.clone()));
                        return BrowseEffect::Search(SearchJob::new(
                            snapshot,
                            &self.cursor,
                            dir,
                            &term,
                        ));
                    }
                } else {
                    return match self.copy_text(snapshot) {
                        Ok(c) => BrowseEffect::Copy(c),
                        Err(e) => {
                            self.notice = match e {
                                CopyError::Empty => "選択がありません",
                                CopyError::Invalid => "選択が失われました",
                                CopyError::Limit => "コピーの上限",
                            };
                            BrowseEffect::Redraw
                        }
                    };
                }
            }
            BrowseCommand::Search(SearchCommand::Start(dir)) => {
                self.draft = Some((dir, String::new()));
            }
            BrowseCommand::Search(SearchCommand::Insert(text)) => {
                if let Some((_, draft)) = &mut self.draft {
                    if !text.chars().any(char::is_control) && draft.len() + text.len() <= MAX_QUERY
                    {
                        draft.push_str(&text);
                    }
                }
            }
            BrowseCommand::Search(SearchCommand::Backspace) => {
                if let Some((_, draft)) = &mut self.draft {
                    draft.pop();
                }
            }
            BrowseCommand::Search(SearchCommand::Clear) => {
                if let Some((_, draft)) = &mut self.draft {
                    draft.clear();
                }
            }
            BrowseCommand::Search(SearchCommand::Repeat { reverse }) => {
                if let Some((dir, text)) = &self.search {
                    let dir = if reverse { opposite(*dir) } else { *dir };
                    let start = self
                        .selection
                        .as_ref()
                        .and_then(|s| s.proof.as_ref())
                        .filter(|p| p.kind == SelectionKind::Search)
                        .map_or(&self.cursor, |p| &p.from);
                    return BrowseEffect::Search(SearchJob::new(snapshot, start, dir, text));
                }
            }
            BrowseCommand::StartSelection(kind) => {
                if let Some(existing) = &self.selection {
                    if existing.kind == kind {
                        self.selection = None;
                    } else {
                        let anchor = existing.anchor.clone();
                        self.select(snapshot, kind, anchor, self.cursor.clone());
                    }
                } else {
                    self.select(snapshot, kind, self.cursor.clone(), self.cursor.clone());
                }
            }
            BrowseCommand::SelectRange { from, to, unit } => {
                if let (Some(mut a), Some(mut b)) =
                    (pos(snapshot, from.0, from.1), pos(snapshot, to.0, to.1))
                {
                    let sel_kind = if unit == SelectUnit::Line {
                        SelectionKind::Line
                    } else {
                        if unit == SelectUnit::Word {
                            let (af, at) = word(snapshot, &a);
                            let (bf, bt) = word(snapshot, &b);
                            if from <= to {
                                a.col = af;
                                b.col = bt;
                            } else {
                                a.col = at;
                                b.col = bf;
                            }
                        }
                        SelectionKind::Character
                    };
                    self.cursor = b.clone();
                    self.select(snapshot, sel_kind, a, b);
                }
            }
            BrowseCommand::ScrollTo { top } => {
                self.top = snapshot.buffer().lines
                    [top.min(snapshot.buffer().lines.len().saturating_sub(height.max(1)))]
                .clone()
            }
            BrowseCommand::Move { unit, direction } => {
                let old = index(snapshot, &self.cursor.row).unwrap_or(0);
                let mut row = old;
                let mut col = self.cursor.col;
                let n = match unit {
                    MoveUnit::Line => 1,
                    MoveUnit::HalfPage => (height / 2).max(1),
                    MoveUnit::Page => height.max(1),
                    _ => 0,
                };
                if n > 0 {
                    row = if direction == Direction::Forward {
                        row.saturating_add(n).min(snapshot.buffer().lines.len() - 1)
                    } else {
                        row.saturating_sub(n)
                    };
                }
                match unit {
                    MoveUnit::Character => {
                        if direction == Direction::Forward {
                            let w = snapshot
                                .row(&self.cursor.row)
                                .and_then(|r| r.columns().nth(col))
                                .map_or(1, |c| c.0.max(1));
                            col = col.saturating_add(w).min(snapshot.header.cols - 1);
                        } else {
                            col = col.saturating_sub(1);
                        }
                    }
                    MoveUnit::Buffer => {
                        row = if direction == Direction::Forward {
                            snapshot.buffer().lines.len() - 1
                        } else {
                            0
                        };
                        col = 0;
                    }
                    MoveUnit::LineStart => col = 0,
                    MoveUnit::LineNonBlank => {
                        col = snapshot
                            .row(&self.cursor.row)
                            .and_then(|r| {
                                r.columns()
                                    .enumerate()
                                    .find(|(_, (w, t))| *w > 0 && !trailing_blank(t))
                                    .map(|(i, _)| i)
                            })
                            .unwrap_or(0);
                    }
                    MoveUnit::LineEnd => {
                        col = snapshot
                            .row(&self.cursor.row)
                            .and_then(|r| {
                                r.columns()
                                    .enumerate()
                                    .filter(|(_, (w, t))| *w > 0 && !trailing_blank(t))
                                    .map(|(i, _)| i)
                                    .last()
                            })
                            .unwrap_or(0);
                    }
                    MoveUnit::Word | MoveUnit::WordEnd | MoveUnit::BigWord | MoveUnit::BigWordEnd => {
                        let big = matches!(unit, MoveUnit::BigWord | MoveUnit::BigWordEnd);
                        let total = snapshot.buffer().lines.len();
                        let ch_class = |t: &str| -> u8 {
                            let Some(c) = t.chars().next() else {
                                return 0;
                            };
                            if c.is_whitespace() {
                                0
                            } else if big || c.is_alphanumeric() || c == '_' {
                                1
                            } else {
                                2
                            }
                        };
                        let row_cells = |r_idx: usize| -> Vec<(usize, u8)> {
                            snapshot
                                .row(&snapshot.buffer().lines[r_idx])
                                .map(|r| {
                                    r.columns()
                                        .enumerate()
                                        .filter(|(_, (w, _))| *w > 0)
                                        .map(|(i, (_, t))| (i, ch_class(t)))
                                        .collect()
                                })
                                .unwrap_or_default()
                        };
                        let cells = row_cells(row);
                        if !cells.is_empty() {
                            let cur = cells
                                .iter()
                                .position(|(i, _)| *i >= col)
                                .unwrap_or(cells.len() - 1);
                            if direction == Direction::Forward {
                                if matches!(unit, MoveUnit::WordEnd | MoveUnit::BigWordEnd) {
                                    let mut p = cur + 1;
                                    while p < cells.len() && cells[p].1 == 0 {
                                        p += 1;
                                    }
                                    if p < cells.len() {
                                        let cls = cells[p].1;
                                        while p + 1 < cells.len() && cells[p + 1].1 == cls {
                                            p += 1;
                                        }
                                        col = cells[p].0;
                                    } else if row + 1 < total {
                                        let mut r = row + 1;
                                        while r < total {
                                            let next_cells = row_cells(r);
                                            if let Some(mut np) =
                                                next_cells.iter().position(|(_, c)| *c != 0)
                                            {
                                                let cls = next_cells[np].1;
                                                while np + 1 < next_cells.len()
                                                    && next_cells[np + 1].1 == cls
                                                {
                                                    np += 1;
                                                }
                                                row = r;
                                                col = next_cells[np].0;
                                                break;
                                            }
                                            r += 1;
                                        }
                                    }
                                } else {
                                    let mut p = cur;
                                    let start_cls = cells[p].1;
                                    while p < cells.len() && cells[p].1 == start_cls {
                                        p += 1;
                                    }
                                    while p < cells.len() && cells[p].1 == 0 {
                                        p += 1;
                                    }
                                    if p < cells.len() {
                                        col = cells[p].0;
                                    } else if row + 1 < total {
                                        let mut r = row + 1;
                                        while r < total {
                                            let next_cells = row_cells(r);
                                            if let Some(np) =
                                                next_cells.iter().position(|(_, c)| *c != 0)
                                            {
                                                row = r;
                                                col = next_cells[np].0;
                                                break;
                                            }
                                            r += 1;
                                        }
                                    }
                                }
                            } else {
                                let mut p = cur;
                                if p > 0 {
                                    p -= 1;
                                    while p > 0 && cells[p].1 == 0 {
                                        p -= 1;
                                    }
                                    if cells[p].1 != 0 {
                                        let cls = cells[p].1;
                                        while p > 0 && cells[p - 1].1 == cls {
                                            p -= 1;
                                        }
                                        col = cells[p].0;
                                    } else if row > 0 {
                                        let mut r = row - 1;
                                        loop {
                                            let prev_cells = row_cells(r);
                                            if let Some(mut np) =
                                                prev_cells.iter().rposition(|(_, c)| *c != 0)
                                            {
                                                let cls = prev_cells[np].1;
                                                while np > 0 && prev_cells[np - 1].1 == cls {
                                                    np -= 1;
                                                }
                                                row = r;
                                                col = prev_cells[np].0;
                                                break;
                                            }
                                            if r == 0 {
                                                break;
                                            }
                                            r -= 1;
                                        }
                                    }
                                } else if row > 0 {
                                    let mut r = row - 1;
                                    loop {
                                        let prev_cells = row_cells(r);
                                        if let Some(mut np) =
                                            prev_cells.iter().rposition(|(_, c)| *c != 0)
                                        {
                                            let cls = prev_cells[np].1;
                                            while np > 0 && prev_cells[np - 1].1 == cls {
                                                np -= 1;
                                            }
                                            row = r;
                                            col = prev_cells[np].0;
                                            break;
                                        }
                                        if r == 0 {
                                            break;
                                        }
                                        r -= 1;
                                    }
                                }
                            }
                        }
                    }
                    MoveUnit::Paragraph => {
                        let total = snapshot.buffer().lines.len();
                        let is_blank = |idx: usize| -> bool {
                            snapshot
                                .row(&snapshot.buffer().lines[idx])
                                .is_none_or(|r| r.columns().all(|(w, t)| w == 0 || trailing_blank(t)))
                        };
                        if direction == Direction::Forward {
                            let mut r = (row + 1).min(total.saturating_sub(1));
                            while r + 1 < total && is_blank(r) {
                                r += 1;
                            }
                            while r + 1 < total && !is_blank(r) {
                                r += 1;
                            }
                            row = r;
                        } else {
                            let mut r = row.saturating_sub(1);
                            while r > 0 && is_blank(r) {
                                r -= 1;
                            }
                            while r > 0 && !is_blank(r) {
                                r -= 1;
                            }
                            row = r;
                        }
                        col = 0;
                    }
                    _ => {}
                }
                self.cursor = pos(snapshot, row, col).unwrap();
                if let Some(sel) = &self.selection {
                    if matches!(sel.kind, SelectionKind::Character | SelectionKind::Line) {
                        self.select(snapshot, sel.kind, sel.anchor.clone(), self.cursor.clone());
                    } else {
                        self.selection = None;
                    }
                }
                let top = index(snapshot, &self.top).unwrap_or(0);
                let newtop = if row < top {
                    row
                } else if row >= top + height.max(1) {
                    row + 1 - height.max(1)
                } else {
                    top
                };
                self.top = snapshot.buffer().lines
                    [newtop.min(snapshot.buffer().lines.len().saturating_sub(height.max(1)))]
                .clone();
                if self.cursor.col < self.left {
                    self.left = self.cursor.col;
                } else if self.cursor.col >= self.left + width.max(1) {
                    self.left = self.cursor.col + 1 - width.max(1);
                }
            }
        }
        BrowseEffect::Redraw
    }
    pub(crate) fn view<'a>(&'a self, snapshot: &Snapshot) -> BrowseDraw<'a> {
        BrowseDraw {
            top: index(snapshot, &self.top).unwrap_or(0),
            left: self.left,
            cursor: index(snapshot, &self.cursor.row).map(|row| (row, self.cursor.col)),
            selection: self
                .selection
                .as_ref()
                .and_then(|s| s.proof.as_ref())
                .filter(|p| valid_proof(snapshot, p)),
        }
    }
    pub(crate) fn search_status(&mut self, step: &SearchStep) {
        self.notice = match step {
            SearchStep::NoMatch => "一致なし",
            SearchStep::Limit => "検索範囲の上限",
            SearchStep::Stale => "出力が更新されました",
            _ => "",
        };
    }
    pub(crate) fn search_editing(&self) -> bool {
        self.draft.is_some()
    }
    pub(crate) fn heading(&self, snapshot: &Snapshot, columns: usize) -> String {
        let mut s = format!(
            "COPY {}/{}",
            index(snapshot, &self.top).unwrap_or(0) + 1,
            snapshot.buffer().lines.len()
        );
        if let Some((d, q)) = &self.draft {
            s.push_str(if *d == Direction::Forward { " /" } else { " ?" });
            s.push_str(q);
        } else if !self.notice.is_empty() {
            s.push(' ');
            s.push_str(self.notice);
        }
        s.chars().take(columns).collect()
    }
    pub(crate) fn copy_text(&self, snapshot: &Snapshot) -> Result<CopyCandidate, CopyError> {
        let s = self.selection.as_ref().ok_or(CopyError::Empty)?;
        let p = s.proof.as_ref().ok_or(CopyError::Limit)?;
        if !valid_proof(snapshot, p) {
            return Err(CopyError::Invalid);
        }
        let mut out = String::new();
        let mut visited = 0usize;
        for (i, key) in p.rows.iter().enumerate() {
            let row = snapshot.row(key).ok_or(CopyError::Invalid)?;
            let start = if i == 0 { p.from.col } else { 0 };
            let end = if i + 1 == p.rows.len() {
                p.to.col
            } else {
                p.cols - 1
            };
            let cont = i + 1 < p.rows.len() && row.wrapped();
            let mut part = String::new();
            for (col, (w, t)) in row.columns().enumerate() {
                if col >= start && col <= end {
                    visited += 1;
                    if visited > SEARCH_CELLS {
                        return Err(CopyError::Limit);
                    }
                }
                if col < start || col > end || w == 0 || row.wide_wrap_pad() && col + 1 == p.cols {
                    continue;
                }
                if let Some(rest) = t.strip_prefix('\t') {
                    part.push(' ');
                    part.push_str(rest);
                } else {
                    part.push_str(t);
                }
                if out.len() + part.len() > MAX_COPY {
                    return Err(CopyError::Limit);
                }
            }
            if !cont {
                while part.ends_with(' ') {
                    part.pop();
                }
            }
            out.push_str(&part);
            if i + 1 < p.rows.len() && !cont {
                out.push('\n');
            }
            if out.len() > MAX_COPY {
                return Err(CopyError::Limit);
            }
        }
        if out.is_empty() {
            return Err(CopyError::Empty);
        }
        Ok(CopyCandidate {
            text: out,
            proof: p.clone(),
        })
    }
    pub(crate) fn validates_copy(&self, snapshot: &Snapshot, p: &SelectionProof) -> bool {
        self.selection.as_ref().and_then(|s| s.proof.as_ref()) == Some(p)
            && valid_proof(snapshot, p)
    }
    pub(crate) fn accept_match(&mut self, snapshot: &Snapshot, range: CellRange) -> bool {
        if index(snapshot, &range.from.row).is_none() || index(snapshot, &range.to.row).is_none() {
            return false;
        }
        self.cursor = range.to.clone();
        let row = index(snapshot, &self.cursor.row).unwrap_or(0);
        let top = index(snapshot, &self.top).unwrap_or(0);
        let height = self.height.max(1);
        let newtop = if row < top {
            row
        } else if row >= top + height {
            row + 1 - height
        } else {
            top
        };
        self.top = snapshot.buffer().lines[newtop.min(
            snapshot
                .buffer()
                .lines
                .len()
                .saturating_sub(self.height.max(1)),
        )]
        .clone();
        if self.cursor.col < self.left {
            self.left = self.cursor.col;
        } else if self.cursor.col >= self.left + self.width.max(1) {
            self.left = self.cursor.col + 1 - self.width.max(1);
        }
        self.select(snapshot, SelectionKind::Search, range.from, range.to);
        true
    }
}
fn opposite(d: Direction) -> Direction {
    if d == Direction::Forward {
        Direction::Backward
    } else {
        Direction::Forward
    }
}
fn word(snapshot: &Snapshot, p: &CellPos) -> (usize, usize) {
    let Some(row) = snapshot.row(&p.row) else {
        return (p.col, p.col);
    };
    let cells: Vec<_> = row.columns().collect();
    let sep = |i: usize| {
        let text = cells[i].1;
        text.is_empty()
            || text
                .chars()
                .any(|c| c.is_whitespace() || "()[]{}'\"`<>|,;".contains(c))
    };
    if sep(p.col) {
        return (p.col, p.col);
    }
    let (mut a, mut b) = (p.col, p.col);
    while a > 0 {
        if cells[a - 1].0 == 0 {
            if a >= 2 && !sep(a - 2) {
                a -= 2;
            } else {
                break;
            }
        } else if !sep(a - 1) {
            a -= 1;
        } else {
            break;
        }
    }
    while b + 1 < cells.len() && (cells[b + 1].0 == 0 || !sep(b + 1)) {
        b += 1;
    }
    (a, b)
}

#[derive(Debug)]
pub(crate) struct SearchJob {
    sequence: u64,
    direction: Direction,
    origin: (usize, usize),
    needle: Vec<char>,
    row: usize,
    col: usize,
    crossed: bool,
    visited: usize,
    maximum: usize,
    scanned_cells: usize,
    scanned_bytes: usize,
    ring: VecDeque<(char, CellPos)>,
}
#[derive(Debug)]
pub(crate) enum SearchStep {
    More,
    Found(CellRange),
    NoMatch,
    Limit,
    Stale,
}
fn fold(ch: char) -> char {
    let mut lower = ch.to_lowercase();
    let first = lower.next().unwrap_or(ch);
    if lower.next().is_none() { first } else { ch }
}
impl SearchJob {
    fn new(snapshot: &Snapshot, start: &CellPos, direction: Direction, term: &str) -> Self {
        let origin = (index(snapshot, &start.row).unwrap_or(0), start.col);
        let needle: Vec<char> = term.chars().map(fold).collect();
        let (mut row, mut col) = origin;
        // Seed a reverse search with at most twice the query length in following cells, so a
        // match starting before the cursor may end after it, even across wraps.
        if direction == Direction::Backward {
            for _ in 0..needle.len().saturating_mul(2) {
                if col + 1 < snapshot.header.cols {
                    col += 1;
                } else if row + 1 < snapshot.buffer().lines.len()
                    && snapshot
                        .row(&snapshot.buffer().lines[row])
                        .is_some_and(|r| r.wrapped())
                {
                    row += 1;
                    col = 0;
                } else {
                    break;
                }
            }
        } else if col + 1 < snapshot.header.cols {
            col += 1;
        } else {
            row += 1;
            col = 0;
        }
        let mut crossed = false;
        if row >= snapshot.buffer().lines.len() {
            row = 0;
            crossed = true;
        }
        let maximum = snapshot
            .buffer()
            .lines
            .len()
            .saturating_mul(snapshot.header.cols)
            .saturating_add(needle.len().saturating_mul(2));
        Self {
            sequence: snapshot.sequence(),
            direction,
            origin,
            needle,
            row,
            col,
            crossed,
            visited: 0,
            maximum,
            scanned_cells: 0,
            scanned_bytes: 0,
            ring: VecDeque::new(),
        }
    }
    pub(crate) fn step(&mut self, snapshot: &Snapshot) -> SearchStep {
        if snapshot.sequence() != self.sequence {
            return SearchStep::Stale;
        }
        if self.needle.is_empty() {
            return SearchStep::NoMatch;
        }
        let lines = &snapshot.buffer().lines;
        let cols = snapshot.header.cols;
        let (mut cells, mut bytes) = (0usize, 0usize);
        let mut cached_row = usize::MAX;
        let mut cached_cells = Vec::new();
        let mut cached_end = 0usize;
        while self.visited < self.maximum {
            let key = &lines[self.row];
            let Some(row) = snapshot.row(key) else {
                return SearchStep::Stale;
            };
            if cached_row != self.row {
                cached_cells = row.columns().collect();
                cached_end = if row.wrapped() {
                    cols - usize::from(row.wide_wrap_pad())
                } else {
                    cached_cells
                        .iter()
                        .enumerate()
                        .filter(|(_, (w, t))| *w > 0 && !trailing_blank(t))
                        .map(|(i, (w, _))| i + *w)
                        .last()
                        .unwrap_or(0)
                };
                cached_row = self.row;
            }
            let Some(&(width, text)) = cached_cells.get(self.col) else {
                return SearchStep::Stale;
            };
            let end = cached_end;
            if self.scanned_cells >= SEARCH_CELLS
                || self.scanned_bytes.saturating_add(text.len()) > SEARCH_BYTES
            {
                return SearchStep::Limit;
            }
            if cells >= STEP_CELLS || bytes.saturating_add(text.len()) > STEP_BYTES {
                return SearchStep::More;
            }
            self.scanned_cells += 1;
            self.scanned_bytes += text.len();
            cells += 1;
            bytes += text.len();
            self.visited += 1;
            if width > 0 && self.col < end {
                let pos = CellPos {
                    row: key.clone(),
                    col: self.col,
                };
                let mut chars = text.chars();
                loop {
                    let Some(ch) = (if self.direction == Direction::Backward {
                        chars.next_back()
                    } else {
                        chars.next()
                    }) else {
                        break;
                    };
                    let ch = fold(if ch == '\t' { ' ' } else { ch });
                    self.ring.push_back((ch, pos.clone()));
                    if self.ring.len() > self.needle.len() {
                        self.ring.pop_front();
                    }
                    let matches = if self.direction == Direction::Forward {
                        self.ring
                            .iter()
                            .map(|(c, _)| *c)
                            .eq(self.needle.iter().copied())
                    } else {
                        self.ring
                            .iter()
                            .map(|(c, _)| *c)
                            .eq(self.needle.iter().rev().copied())
                    };
                    if self.ring.len() == self.needle.len() && matches {
                        let (from, to) = if self.direction == Direction::Forward {
                            (
                                self.ring.front().unwrap().1.clone(),
                                self.ring.back().unwrap().1.clone(),
                            )
                        } else {
                            (
                                self.ring.back().unwrap().1.clone(),
                                self.ring.front().unwrap().1.clone(),
                            )
                        };
                        let coordinate = (index(snapshot, &from.row).unwrap_or(0), from.col);
                        let eligible = match (self.direction, self.crossed) {
                            (Direction::Forward, false) => coordinate > self.origin,
                            (Direction::Forward, true) => coordinate <= self.origin,
                            (Direction::Backward, false) => coordinate < self.origin,
                            (Direction::Backward, true) => coordinate >= self.origin,
                        };
                        if eligible {
                            return SearchStep::Found(CellRange { from, to });
                        }
                    }
                }
            }
            match self.direction {
                Direction::Forward => {
                    if self.col + 1 < cols {
                        self.col += 1;
                    } else {
                        let wraps = row.wrapped();
                        self.col = 0;
                        if self.row + 1 < lines.len() {
                            self.row += 1;
                            if !wraps {
                                self.ring.clear();
                            }
                        } else {
                            self.row = 0;
                            self.crossed = true;
                            self.ring.clear();
                        }
                    }
                }
                Direction::Backward => {
                    if self.col > 0 {
                        self.col -= 1;
                    } else if self.row > 0 {
                        self.row -= 1;
                        self.col = cols - 1;
                        if !snapshot.row(&lines[self.row]).is_some_and(|r| r.wrapped()) {
                            self.ring.clear();
                        }
                    } else {
                        self.row = lines.len() - 1;
                        self.col = cols - 1;
                        self.crossed = true;
                        self.ring.clear();
                    }
                }
            }
        }
        SearchStep::NoMatch
    }
}
