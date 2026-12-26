//! Client-local, bounded graph placement and gesture state.
use std::collections::{HashMap, HashSet};
use unicode_width::UnicodeWidthChar;
use uuid::Uuid;

pub(super) const NODE_W: i32 = 24;
pub(super) const NODE_H: i32 = 5;
const BOUND: i32 = 4096;

/// Remove terminal and directional controls before clipping by display cells.
pub(super) fn safe_label(text: &str, width: usize) -> String {
    let mut cells = 0;
    text.chars().filter(|c| {
        !c.is_control() && !matches!(*c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    }).take_while(|c| {
        let next = cells + c.width().unwrap_or(0);
        if next > width { false } else { cells = next; true }
    }).collect()
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Point {
    pub x: i32,
    pub y: i32,
}
impl Point {
    fn add(self, dx: i32, dy: i32) -> Self {
        Self {
            x: self.x.saturating_add(dx).clamp(-BOUND, BOUND),
            y: self.y.saturating_add(dy).clamp(-BOUND, BOUND),
        }
    }
}
#[derive(Clone, Copy)]
struct Drag {
    target: Option<Uuid>,
    start: Point,
    origin: Point,
    moved: bool,
}
#[derive(Default)]
pub(super) struct Layout {
    pub positions: HashMap<Uuid, Point>,
    pub pan: Point,
    pub selected: Option<Uuid>,
    drag: Option<Drag>,
    geometry: Option<(usize, usize)>,
}
impl Layout {
    pub fn sync(&mut self, panes: &[Uuid], columns: usize, rows: usize) {
        let live: HashSet<_> = panes.iter().copied().collect();
        self.positions.retain(|id, _| live.contains(id));
        if self.selected.is_some_and(|id| !live.contains(&id)) {
            self.selected = None;
        }
        if self
            .drag
            .is_some_and(|d| d.target.is_some_and(|id| !live.contains(&id)))
        {
            self.drag = None;
        }
        let cols = (columns.min(240) / 30).max(1);
        for (slot, id) in panes.iter().enumerate() {
            if self.positions.contains_key(id) {
                continue;
            }
            // At most 64 existing nodes can occupy candidates; never scan a
            // virtual coordinate range proportional to pan or distance.
            for offset in 0..=panes.len() {
                let free = slot + offset;
                let candidate = Point {
                    x: 2 + ((free % cols) * 30) as i32,
                    y: 2 + ((free / cols) * 8) as i32,
                };
                if self.positions.values().all(|p| {
                    (p.x - candidate.x).abs() >= NODE_W + 2
                        || (p.y - candidate.y).abs() >= NODE_H + 2
                }) {
                    self.positions.insert(*id, candidate);
                    break;
                }
            }
        }
        if self.geometry.is_some_and(|old| old != (columns, rows)) {
            self.drag = None;
        }
        self.geometry = Some((columns, rows));
    }
    pub fn invalidate(&mut self) {
        self.drag = None;
        self.geometry = None;
    }
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    pub fn reset(&mut self) {
        self.positions.clear();
        self.pan = Point::default();
        self.drag = None;
    }
    pub fn move_by(&mut self, dx: i32, dy: i32) {
        if let Some(position) = self.selected.and_then(|id| self.positions.get_mut(&id)) {
            *position = position.add(dx, dy);
        } else {
            self.pan = self.pan.add(dx, dy);
        }
    }
    pub fn begin(&mut self, target: Option<Uuid>, point: Point) {
        let origin = match target {
            Some(id) => match self.positions.get(&id) {
                Some(p) => *p,
                None => return,
            },
            None => self.pan,
        };
        self.selected = target;
        self.drag = Some(Drag {
            target,
            start: point,
            origin,
            moved: false,
        });
    }
    /// Recomputes from the original press, including on release if motion was lost.
    /// Uses a 2-cell Manhattan threshold (matching TS `GraphView.ts:199`) so 1-cell jitter doesn't block clicks.
    pub fn drag(&mut self, point: Point, release: bool) -> Option<Uuid> {
        let drag = self.drag.as_mut()?;
        let dx = point.x.saturating_sub(drag.start.x);
        let dy = point.y.saturating_sub(drag.start.y);
        drag.moved |= dx.saturating_abs().saturating_add(dy.saturating_abs()) >= 2;
        if drag.moved {
            let next = drag.origin.add(dx, dy);
            if let Some(id) = drag.target {
                if let Some(p) = self.positions.get_mut(&id) {
                    *p = next;
                }
            } else {
                self.pan = next;
            }
        }
        if release {
            let click = (!drag.moved).then_some(drag.target).flatten();
            self.drag = None;
            click
        } else {
            None
        }
    }
}

/// Clip an axis-aligned segment before iterating cells, independent of virtual distance.
pub(super) fn clipped_segment(a: Point, b: Point, width: usize, height: usize) -> Vec<Point> {
    let w = width.min(240) as i32;
    let h = height.min(80) as i32;
    if w == 0 || h == 0 {
        return Vec::new();
    }
    if a.x == b.x && (0..w).contains(&a.x) {
        let lo = a.y.min(b.y).max(0);
        let hi = a.y.max(b.y).min(h - 1);
        if lo <= hi {
            return (lo..=hi).map(|y| Point { x: a.x, y }).collect();
        }
    } else if a.y == b.y && (0..h).contains(&a.y) {
        let lo = a.x.min(b.x).max(0);
        let hi = a.x.max(b.x).min(w - 1);
        if lo <= hi {
            return (lo..=hi).map(|x| Point { x, y: a.y }).collect();
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn node_and_background_drags_survive_own_redraw_and_never_click_after_motion() {
        let id = Uuid::from_u128(1);
        let mut l = Layout::default();
        l.sync(&[id], 80, 24);
        let start = l.positions[&id];
        l.begin(Some(id), Point { x: 4, y: 4 });
        l.drag(Point { x: 5, y: 4 }, false);
        l.sync(&[id], 80, 24);
        l.drag(Point { x: 7, y: 6 }, false);
        assert_eq!(l.drag(Point { x: 8, y: 6 }, true), None);
        assert_eq!(l.positions[&id], start.add(4, 2));
        l.begin(None, Point { x: 0, y: 0 });
        assert_eq!(l.drag(Point { x: 3, y: 2 }, true), None);
        assert_eq!(l.pan, Point { x: 3, y: 2 });
        l.begin(Some(id), Point { x: 0, y: 0 });
        assert_eq!(l.drag(Point { x: 0, y: 0 }, true), Some(id));
    }
    #[test]
    fn resize_invalidates_gesture_and_extreme_segments_are_clipped() {
        let id = Uuid::from_u128(1);
        let mut l = Layout::default();
        l.sync(&[id], 80, 24);
        l.begin(Some(id), Point::default());
        l.sync(&[id], 81, 24);
        assert_eq!(l.drag(Point { x: 3, y: 0 }, true), None);
        assert_eq!(
            clipped_segment(Point { x: -4096, y: 1 }, Point { x: 4096, y: 1 }, 400, 90).len(),
            240
        );
        l.pan = Point { x: 4096, y: -4096 };
        l.move_by(i32::MAX, i32::MIN);
        assert_eq!(l.pan, Point { x: 4096, y: -4096 });
    }
    #[test]
    fn labels_strip_terminal_and_direction_controls_and_clip_wide_characters() {
        assert_eq!(safe_label("a\u{1b}[31m\u{202e}猫b", 7), "a[31m猫");
        assert_eq!(safe_label("猫猫", 3), "猫");
    }
}
