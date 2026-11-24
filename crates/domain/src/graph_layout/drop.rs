use super::candidates::{FRAME_GAP, GRID, in_search_bounds, ordered_points, snap};
use super::{Frame, FrameId, Pair, Point, Positions, Rect, Top, TopFrames, top_frames};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DropError {
    UnknownPane,
    InvalidPosition,
    NoSpace,
}

struct DropSearch<'a> {
    topology: &'a [Top],
    previous: Vec<Option<TopFrames<'a>>>,
    touched: Vec<bool>,
}

impl<'a> DropSearch<'a> {
    fn new(
        topology: &'a [Top],
        saved: &Positions,
        requested: &Positions,
    ) -> Result<Self, DropError> {
        let mut found = 0;
        let touched = topology
            .iter()
            .map(|top| {
                let present = top
                    .members()
                    .iter()
                    .flat_map(|member| &member.panes)
                    .filter(|pane| requested.contains_key(pane))
                    .count();
                found += present;
                present > 0
            })
            .collect();
        if found != requested.len() {
            return Err(DropError::UnknownPane);
        }
        Ok(Self {
            topology,
            previous: topology.iter().map(|top| top_frames(top, saved)).collect(),
            touched,
        })
    }

    fn updated_groups(&self, points: &Positions) -> Vec<Option<TopFrames<'a>>> {
        self.topology
            .iter()
            .zip(&self.touched)
            .map(|(top, touched)| {
                if *touched {
                    top_frames(top, points)
                } else {
                    None
                }
            })
            .collect()
    }

    fn frame_at<'group>(
        &'group self,
        changed: Option<&'group [Option<TopFrames<'a>>]>,
        index: usize,
    ) -> Option<&'group TopFrames<'a>> {
        if self.touched[index] {
            if let Some(changed) = changed {
                return changed[index].as_ref();
            }
        }
        self.previous[index].as_ref()
    }

    fn areas(
        &self,
        changed: Option<&[Option<TopFrames<'a>>]>,
        gap: f64,
    ) -> BTreeMap<Pair<'a>, f64> {
        super::areas_from_groups(
            self.topology.len(),
            |index| self.touched[index],
            |index| self.frame_at(changed, index),
            gap,
        )
    }

    fn offsets(
        &self,
        current: &[Option<TopFrames<'a>>],
        requested: &Positions,
        restore: Option<Point>,
    ) -> Vec<Point> {
        let Some(moved) = Rect::union(current.iter().flatten().map(|group| group.outer.rect))
        else {
            return Vec::new();
        };
        let mut x_offsets = vec![0.0];
        let mut y_offsets = vec![0.0];
        let mut far_right = moved.right();
        let mut siblings = Vec::new();
        let mut moved_members = Vec::new();
        for (index, previous) in self.previous.iter().enumerate() {
            let Some(previous) = previous.as_ref() else {
                continue;
            };
            if !self.touched[index] {
                let other = previous.outer.rect;
                far_right = far_right.max(other.right());
                align_edges(moved, other, &mut x_offsets, &mut y_offsets);
                continue;
            }
            for frame in &previous.children {
                let containing_pane_moved = self.topology[index].members().iter().any(|member| {
                    frame.id == FrameId::Workspace(member.workspace_id)
                        && member.panes.iter().any(|pane| requested.contains_key(pane))
                });
                if containing_pane_moved {
                    if let Some(frame) = current[index]
                        .as_ref()
                        .and_then(|group| child_by_id(&group.children, frame.id))
                    {
                        moved_members.push(frame.rect);
                    }
                } else {
                    siblings.push(frame.rect);
                }
            }
        }
        if let Some(affected_members) = Rect::union(moved_members) {
            for other in siblings {
                align_edges(affected_members, other, &mut x_offsets, &mut y_offsets);
            }
        }
        if let Some(restore) = restore {
            x_offsets.push(restore.x);
            y_offsets.push(restore.y);
        }
        let mut offsets = ordered_points(
            x_offsets.into_iter().map(snap).collect(),
            y_offsets.into_iter().map(snap).collect(),
        );
        offsets.push(Point {
            x: snap(far_right + FRAME_GAP - moved.x + GRID),
            y: 0.0,
        });
        offsets
    }
}

fn child_by_id<'group, 'a>(
    children: &'group [Frame<'a>],
    id: FrameId<'a>,
) -> Option<&'group Frame<'a>> {
    children.iter().find(|child| child.id == id)
}

fn align_edges(moved: Rect, other: Rect, x_offsets: &mut Vec<f64>, y_offsets: &mut Vec<f64>) {
    x_offsets.extend([
        other.x - FRAME_GAP - moved.right(),
        other.right() + FRAME_GAP - moved.x,
        other.x - moved.x,
    ]);
    y_offsets.extend([
        other.y - FRAME_GAP - moved.bottom(),
        other.bottom() + FRAME_GAP - moved.y,
        other.y - moved.y,
    ]);
}

fn acceptable(areas: BTreeMap<Pair<'_>, f64>, baseline: &BTreeMap<Pair<'_>, f64>) -> bool {
    areas
        .into_iter()
        .all(|(pair, area)| area <= baseline.get(&pair).copied().unwrap_or_default())
}

/// Find the nearest allowed adjustment without changing the requested points' relative positions.
pub fn resolve_drop(
    topology: &[Top],
    saved: &Positions,
    requested: &[(Uuid, Point)],
) -> Result<Positions, DropError> {
    if requested.is_empty() {
        return Ok(Positions::new());
    }
    if requested.iter().any(|(_, point)| !point.is_bounded()) {
        return Err(DropError::InvalidPosition);
    }
    let restore = requested.iter().find_map(|(id, desired)| {
        let before = saved.get(id)?;
        Some(Point {
            x: before.x - desired.x,
            y: before.y - desired.y,
        })
    });
    let points: Positions = requested.iter().copied().collect();
    if points.len() != requested.len() {
        return Err(DropError::InvalidPosition);
    }
    let search = DropSearch::new(topology, saved, &points)?;
    let mut next = saved.clone();
    next.extend(&points);
    let intended = search.updated_groups(&next);
    let baseline = search.areas(None, 0.0);
    if acceptable(search.areas(Some(&intended), 0.0), &baseline) {
        return Ok(points);
    }

    let offsets = search.offsets(&intended, &points, restore);
    let baseline_with_gap = search.areas(None, FRAME_GAP);
    for gap in [FRAME_GAP, 0.0] {
        for offset in &offsets {
            if points
                .values()
                .any(|point| !in_search_bounds(point.by(*offset)))
            {
                continue;
            }
            for (&id, &point) in &points {
                next.insert(id, point.by(*offset));
            }
            let changed = search.updated_groups(&next);
            let fitting = acceptable(search.areas(Some(&changed), 0.0), &baseline);
            if fitting
                && (gap == 0.0 || acceptable(search.areas(Some(&changed), gap), &baseline_with_gap))
            {
                return Ok(points
                    .iter()
                    .map(|(&id, &point)| (id, point.by(*offset)))
                    .collect());
            }
        }
    }
    Err(DropError::NoSpace)
}
