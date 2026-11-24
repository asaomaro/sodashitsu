use super::candidates::{FRAME_GAP, GRID, in_search_bounds, ordered_points, snap};
use super::{
    FRAME_HEADING, FRAME_PADDING, FrameId, NODE_HEIGHT, NODE_WIDTH, Point, Positions, Rect, Top,
    TopFrames, enclosing_points, frames_from_members, top_frames,
};
use uuid::Uuid;

const CELL_WIDTH: f64 = NODE_WIDTH + GRID * 2.0;
const CELL_HEIGHT: f64 = NODE_HEIGHT + GRID * 2.0;
const FRAME_ORIGIN: f64 = GRID;
const CELL_SCAN_MAX: usize = 32;
const CELL_EXPAND_MAX: usize = 2;
const RIGHT_GROW_RATIO: usize = 4;
const RIGHT_GROW_SINGLE_ROW: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlacementError {
    UnknownWorkspace,
    NoSpace,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Translation<'a> {
    pub scope: FrameId<'a>,
    pub offset: Point,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement<'a> {
    pub position: Point,
    pub translation: Option<Translation<'a>>,
}

#[derive(Clone, Copy)]
enum Scope {
    Member,
    Top,
}

struct PlacementSearch<'a> {
    top: &'a Top,
    member: usize,
    points: Vec<Vec<Point>>,
    neighbors: Vec<TopFrames<'a>>,
}

impl<'a> PlacementSearch<'a> {
    fn frames(&self, points: &[Vec<Point>]) -> Option<TopFrames<'a>> {
        frames_from_members(self.top, |index| {
            enclosing_points(points[index].iter().copied())
        })
    }

    fn fits(&self, baseline: Option<&TopFrames<'_>>, after: &TopFrames<'_>, gap: f64) -> bool {
        let neighbors_fit = self.neighbors.iter().all(|neighbor| {
            let previous = baseline.map_or(0.0, |before| {
                before.outer.rect.overlap(neighbor.outer.rect, gap)
            });
            after.outer.rect.overlap(neighbor.outer.rect, gap) <= previous
        });
        if !neighbors_fit {
            return false;
        }
        let previous = |first: FrameId<'_>, second: FrameId<'_>| {
            let children = &baseline?.children;
            let first = children.iter().find(|frame| frame.id == first)?;
            let second = children.iter().find(|frame| frame.id == second)?;
            Some(first.rect.overlap(second.rect, gap))
        };
        after.children.iter().enumerate().all(|(index, child)| {
            after.children[..index].iter().all(|other| {
                child.rect.overlap(other.rect, gap) <= previous(child.id, other.id).unwrap_or(0.0)
            })
        })
    }

    fn moved(&self, index: usize, scope: Scope) -> bool {
        matches!(scope, Scope::Top) || index == self.member
    }

    fn search_translation(&self, points: &[Point], scope: Scope) -> Option<Point> {
        let mut changing = self.points.clone();
        changing[self.member] = points.to_vec();
        let moving_rectangle = Rect::union(
            changing
                .iter()
                .enumerate()
                .filter(|(index, _)| self.moved(*index, scope))
                .filter_map(|(_, points)| enclosing_points(points.iter().copied())),
        )?;
        let mut fixed = self.points.clone();
        for (index, points) in fixed.iter_mut().enumerate() {
            if self.moved(index, scope) {
                points.clear();
            }
        }
        let base = self.frames(&fixed);
        let mut xs = vec![FRAME_ORIGIN];
        let mut ys = vec![FRAME_ORIGIN];
        let mut far_right = FRAME_ORIGIN;
        let frames = self
            .neighbors
            .iter()
            .chain(base.iter())
            .flat_map(|frames| std::iter::once(&frames.outer).chain(&frames.children));
        for frame in frames {
            let r = frame.rect;
            xs.extend([
                r.x,
                r.right() + FRAME_GAP,
                r.x - moving_rectangle.width - FRAME_GAP,
            ]);
            ys.extend([
                r.y,
                r.bottom() + FRAME_GAP,
                r.y - moving_rectangle.height - FRAME_GAP,
            ]);
            far_right = far_right.max(r.right() + FRAME_GAP);
        }
        let mut candidates = ordered_points(xs, ys);
        candidates.push(Point {
            x: far_right,
            y: FRAME_ORIGIN,
        });
        let mut next = changing.clone();
        for gap in [FRAME_GAP, 0.0] {
            for target in candidates
                .iter()
                .copied()
                .filter(|point| in_search_bounds(*point))
            {
                let offset = Point {
                    x: snap(target.x - moving_rectangle.x),
                    y: snap(target.y - moving_rectangle.y),
                };
                let mut valid = true;
                for (index, points) in changing.iter().enumerate() {
                    if !self.moved(index, scope) {
                        continue;
                    }
                    next[index].clear();
                    for point in points {
                        let shifted = point.by(offset);
                        valid &= shifted.is_bounded();
                        next[index].push(shifted);
                    }
                }
                if !valid {
                    continue;
                }
                if let Some(current) = self.frames(&next) {
                    if self.fits(base.as_ref(), &current, gap)
                        && (gap == 0.0 || self.fits(base.as_ref(), &current, 0.0))
                    {
                        return Some(offset);
                    }
                }
            }
        }
        None
    }

    fn relocate(&self, points: &[Point]) -> Option<Translation<'a>> {
        if let Some(offset) = self.search_translation(points, Scope::Member) {
            return Some(Translation {
                scope: FrameId::Workspace(self.top.members()[self.member].workspace_id),
                offset,
            });
        }
        let Top::Worktree { key, .. } = self.top else {
            return None;
        };
        self.search_translation(points, Scope::Top)
            .map(|offset| Translation {
                scope: FrameId::Worktree(key),
                offset,
            })
    }

    fn first(&self) -> Option<Placement<'a>> {
        let origin = Point { x: 0.0, y: 0.0 };
        if let Some(position) = self.search_translation(&[origin], Scope::Member) {
            return Some(Placement {
                position,
                translation: None,
            });
        }
        let existing = Rect::union(
            self.points
                .iter()
                .filter_map(|points| enclosing_points(points.iter().copied())),
        )?;
        let initial = Point {
            x: snap(existing.right() + FRAME_GAP + FRAME_PADDING),
            y: snap(existing.y + FRAME_HEADING),
        };
        let translation = self.relocate(&[initial])?;
        Some(Placement {
            position: initial.by(translation.offset),
            translation: Some(translation),
        })
    }

    fn point_clear(&self, point: Point, gap: f64) -> bool {
        self.points[self.member]
            .iter()
            .all(|existing| point.rect().overlap(existing.rect(), gap) == 0.0)
    }

    fn grow(&self) -> Option<Placement<'a>> {
        let points = &self.points[self.member];
        let frame = Rect::union(points.iter().copied().map(Point::rect))?;
        let origin = Point {
            x: snap(frame.x),
            y: snap(frame.y),
        };
        let footprint = GridFootprint::new(frame, origin, points.len());
        let old_frames = self.frames(&self.points);
        let cells = footprint.cells();
        let mut next = self.points.clone();
        next[self.member].push(origin);
        let new_index = points.len();
        for gap in [FRAME_GAP, 0.0] {
            for cell in &cells {
                let position = cell_point(origin, cell.column, cell.row);
                if !in_search_bounds(position) || !self.point_clear(position, gap) {
                    continue;
                }
                next[self.member][new_index] = position;
                let current = self.frames(&next)?;
                if self.fits(old_frames.as_ref(), &current, gap)
                    && (gap == 0.0 || self.fits(old_frames.as_ref(), &current, 0.0))
                {
                    return Some(Placement {
                        position,
                        translation: None,
                    });
                }
            }
        }
        self.relocate_to_grow(origin, &footprint)
    }

    fn relocate_to_grow(&self, origin: Point, footprint: &GridFootprint) -> Option<Placement<'a>> {
        let points = &self.points[self.member];
        let columns = footprint.wrap_columns.max(footprint.real_columns);
        // One existing pane can cover at most two columns. There is no need
        // to walk the entire width of an unusually wide saved rectangle.
        let scan_columns = columns.min(points.len() * 2 + 1);
        let position = (0..=points.len() + 1)
            .flat_map(|row| (0..scan_columns).map(move |column| cell_point(origin, column, row)))
            .find(|point| self.point_clear(*point, 0.0))
            .or_else(|| {
                let fallback = cell_point(origin, columns, 0);
                self.point_clear(fallback, 0.0).then_some(fallback)
            })?;
        let reserve_count = ((points.len() + 1) * 2).max(4);
        let reserve_columns = columns
            .min(CELL_SCAN_MAX)
            .max(square_columns(reserve_count));
        let mut with_reserve = points.clone();
        with_reserve.push(position);
        let ordinary = with_reserve.clone();
        with_reserve.extend(
            (0..reserve_count)
                .map(|index| cell_point(origin, index % reserve_columns, index / reserve_columns)),
        );
        // Recheck the real placement after finding space for future nodes.
        let proposed = self.relocate(&with_reserve);
        let translation = proposed.or_else(|| self.relocate(&ordinary))?;
        Some(Placement {
            position: position.by(translation.offset),
            translation: Some(translation),
        })
    }
}

struct GridFootprint {
    rows: usize,
    columns: usize,
    real_columns: usize,
    wrap_columns: usize,
}

#[derive(Clone, Copy)]
struct Cell {
    row: usize,
    column: usize,
    cost: usize,
    down: usize,
}

impl GridFootprint {
    fn new(bounds: Rect, origin: Point, placed: usize) -> Self {
        let real_columns = ((bounds.right() - origin.x) / CELL_WIDTH).ceil().max(1.0) as usize;
        let rows = ((bounds.bottom() - origin.y) / CELL_HEIGHT).ceil().max(1.0) as usize;
        Self {
            rows: rows.min(CELL_SCAN_MAX),
            columns: real_columns.min(CELL_SCAN_MAX),
            real_columns,
            wrap_columns: square_columns(placed + 1),
        }
    }

    fn cells(&self) -> Vec<Cell> {
        let mut result = Vec::new();
        for row in 0..self.rows + CELL_EXPAND_MAX {
            for column in 0..self.columns + CELL_EXPAND_MAX {
                let wide = column >= self.columns.max(self.wrap_columns);
                let rows_allow = column < self.wrap_columns.max(self.rows * RIGHT_GROW_RATIO);
                let single_row_allows = self.rows <= 1 && column < RIGHT_GROW_SINGLE_ROW;
                if wide && !rows_allow && !single_row_allows {
                    continue;
                }
                let right = (column + 1).saturating_sub(self.columns);
                let down = (row + 1).saturating_sub(self.rows);
                let cost = right + down + if wide { 100 } else { 0 };
                result.push(Cell {
                    row,
                    column,
                    cost,
                    down,
                });
            }
        }
        result.sort_by_key(|cell| (cell.cost, cell.down, cell.row, cell.column));
        result
    }
}

fn square_columns(count: usize) -> usize {
    (count as f64).sqrt().ceil().max(1.0) as usize
}

fn cell_point(origin: Point, column: usize, row: usize) -> Point {
    Point {
        x: origin.x + column as f64 * CELL_WIDTH,
        y: origin.y + row as f64 * CELL_HEIGHT,
    }
}

/// Find a position for another node in the given workspace.
pub fn place_node<'a>(
    topology: &'a [Top],
    positions: &Positions,
    workspace: Uuid,
) -> Result<Placement<'a>, PlacementError> {
    let (top_index, member) = topology
        .iter()
        .enumerate()
        .find_map(|(top_index, top)| {
            top.members()
                .iter()
                .position(|member| member.workspace_id == workspace)
                .map(|member| (top_index, member))
        })
        .ok_or(PlacementError::UnknownWorkspace)?;
    let top = &topology[top_index];
    let points = top
        .members()
        .iter()
        .map(|member| {
            member
                .panes
                .iter()
                .filter_map(|pane| positions.get(pane).copied())
                .filter(|point| point.is_bounded())
                .collect()
        })
        .collect();
    let neighbors = topology
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != top_index)
        .filter_map(|(_, top)| top_frames(top, positions))
        .collect();
    let search = PlacementSearch {
        top,
        member,
        points,
        neighbors,
    };
    let result = if search.points[member].is_empty() {
        search.first()
    } else {
        search.grow()
    };
    result.ok_or(PlacementError::NoSpace)
}
