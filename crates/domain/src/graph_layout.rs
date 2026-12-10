//! Geometry for the current pane graph, in world coordinates.
use crate::{GRAPH_COORDINATE_LIMIT, graph_links::Endpoint};
use serde::Serialize;
use std::collections::BTreeMap;
use uuid::Uuid;

mod arrangement;
mod candidates;
mod drop;
mod placement;
pub use arrangement::{fill_positions, local_members, local_topology};
pub use drop::{DropError, resolve_drop};
pub use placement::{Placement, PlacementError, Translation, place_node};

const NODE_WIDTH: f64 = 200.0;
const NODE_HEIGHT: f64 = 80.0;
const FRAME_PADDING: f64 = 20.0;
const FRAME_HEADING: f64 = 40.0;
const FRAME_MIN_WIDTH: f64 = 320.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    fn by(self, delta: Self) -> Self {
        Self {
            x: self.x + delta.x,
            y: self.y + delta.y,
        }
    }

    fn is_bounded(self) -> bool {
        let bounds = -GRAPH_COORDINATE_LIMIT..=GRAPH_COORDINATE_LIMIT;
        bounds.contains(&self.x) && bounds.contains(&self.y)
    }

    fn rect(self) -> Rect {
        Rect {
            x: self.x,
            y: self.y,
            width: NODE_WIDTH,
            height: NODE_HEIGHT,
        }
    }
}

pub type Positions = BTreeMap<Uuid, Point>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub workspace_id: Uuid,
    pub panes: Vec<Uuid>,
}

/// The caller supplies the current topology in display order, with distinct
/// workspace, worktree, and pane identifiers within their respective kinds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Top {
    Workspace(Member),
    Worktree { key: String, members: Vec<Member> },
}

impl Top {
    pub(crate) fn members(&self) -> &[Member] {
        match self {
            Self::Workspace(member) => std::slice::from_ref(member),
            Self::Worktree { members, .. } => members,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum FrameId<'a> {
    Workspace(Uuid),
    Machine(Uuid),
    Worktree(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    fn right(self) -> f64 {
        self.x + self.width
    }

    fn bottom(self) -> f64 {
        self.y + self.height
    }

    fn union(rectangles: impl IntoIterator<Item = Self>) -> Option<Self> {
        let mut rectangles = rectangles.into_iter();
        let first = rectangles.next()?;
        let (mut left, mut top, mut right, mut bottom) =
            (first.x, first.y, first.right(), first.bottom());
        for rect in rectangles {
            left = left.min(rect.x);
            top = top.min(rect.y);
            right = right.max(rect.right());
            bottom = bottom.max(rect.bottom());
        }
        Some(Self {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        })
    }

    fn padded_frame(self) -> Self {
        Self {
            x: self.x - FRAME_PADDING,
            y: self.y - FRAME_HEADING,
            width: (self.width + FRAME_PADDING * 2.0).max(FRAME_MIN_WIDTH),
            height: self.height + FRAME_HEADING + FRAME_PADDING,
        }
    }

    fn overlap(self, other: Self, separation: f64) -> f64 {
        let margin = separation / 2.0;
        let width = (self.right() + margin).min(other.right() + margin)
            - (self.x - margin).max(other.x - margin);
        let height = (self.bottom() + margin).min(other.bottom() + margin)
            - (self.y - margin).max(other.y - margin);
        width.max(0.0) * height.max(0.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame<'a> {
    pub id: FrameId<'a>,
    pub parent: Option<FrameId<'a>>,
    pub rect: Rect,
}

struct TopFrames<'a> {
    outer: Frame<'a>,
    children: Vec<Frame<'a>>,
}

fn enclosing_points(points: impl IntoIterator<Item = Point>) -> Option<Rect> {
    Some(Rect::union(points.into_iter().map(Point::rect))?.padded_frame())
}

fn top_frames<'a>(top: &'a Top, positions: &Positions) -> Option<TopFrames<'a>> {
    frames_from_members(top, |index| {
        enclosing_points(
            top.members()[index]
                .panes
                .iter()
                .filter_map(|pane| positions.get(pane).copied())
                .filter(|point| point.is_bounded()),
        )
    })
}

fn frames_from_members<'a>(
    top: &'a Top,
    mut rect_for: impl FnMut(usize) -> Option<Rect>,
) -> Option<TopFrames<'a>> {
    let member_frame = |member: &Member, parent, rect| Frame {
        id: FrameId::Workspace(member.workspace_id),
        parent,
        rect,
    };
    match top {
        Top::Workspace(member) => Some(TopFrames {
            outer: member_frame(member, None, rect_for(0)?),
            children: Vec::new(),
        }),
        Top::Worktree { key, members } => {
            let id = FrameId::Worktree(key);
            let children: Vec<_> = members
                .iter()
                .enumerate()
                .filter_map(|(index, member)| {
                    Some(member_frame(member, Some(id), rect_for(index)?))
                })
                .collect();
            let rect = Rect::union(children.iter().map(|frame| frame.rect))?.padded_frame();
            Some(TopFrames {
                outer: Frame {
                    id,
                    parent: None,
                    rect,
                },
                children,
            })
        }
    }
}

/// Return positioned frames in display order, with each worktree before its children.
pub fn frames<'a>(topology: &'a [Top], positions: &Positions) -> Vec<Frame<'a>> {
    topology
        .iter()
        .filter_map(|top| top_frames(top, positions))
        .flat_map(|frames| std::iter::once(frames.outer).chain(frames.children))
        .collect()
}

type Pair<'a> = (FrameId<'a>, FrameId<'a>);

fn record_overlap<'a>(
    areas: &mut BTreeMap<Pair<'a>, f64>,
    first: Frame<'a>,
    second: Frame<'a>,
    separation: f64,
) {
    let area = first.rect.overlap(second.rect, separation);
    if area > 0.0 {
        areas.insert((first.id.min(second.id), first.id.max(second.id)), area);
    }
}

fn overlap_areas<'a>(
    topology: &'a [Top],
    positions: &Positions,
    separation: f64,
) -> BTreeMap<Pair<'a>, f64> {
    let groups: Vec<_> = topology
        .iter()
        .map(|top| top_frames(top, positions))
        .collect();
    areas_from_groups(
        groups.len(),
        |_| true,
        |index| groups[index].as_ref(),
        separation,
    )
}

fn areas_from_groups<'group, 'a: 'group>(
    count: usize,
    touched: impl Fn(usize) -> bool,
    group_at: impl Fn(usize) -> Option<&'group TopFrames<'a>>,
    separation: f64,
) -> BTreeMap<Pair<'a>, f64> {
    let mut areas = BTreeMap::new();
    for index in 0..count {
        let Some(group) = group_at(index) else {
            continue;
        };
        for previous in 0..index {
            if (touched(index) || touched(previous))
                && let Some(other) = group_at(previous)
            {
                record_overlap(&mut areas, other.outer, group.outer, separation);
            }
        }
        if touched(index) {
            for (index, &child) in group.children.iter().enumerate() {
                for &previous in &group.children[..index] {
                    record_overlap(&mut areas, previous, child, separation);
                }
            }
        }
    }
    areas
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlapIncrease<'a> {
    pub first: FrameId<'a>,
    pub second: FrameId<'a>,
    pub before: f64,
    pub after: f64,
}

/// Report only the frame pairs whose actual intersection grew.
pub fn overlap_increases<'a>(
    topology: &'a [Top],
    before: &Positions,
    after: &Positions,
) -> Vec<OverlapIncrease<'a>> {
    let previous = overlap_areas(topology, before, 0.0);
    overlap_areas(topology, after, 0.0)
        .into_iter()
        .filter_map(|((first, second), after)| {
            let before = previous.get(&(first, second)).copied().unwrap_or_default();
            (after > before).then_some(OverlapIncrease {
                first,
                second,
                before,
                after,
            })
        })
        .collect()
}

/// Compare the same current local topology and retained remote-node structure on
/// both sides. Remote machines remain frames even while their peer is offline.
pub fn graph_overlap_increases<'a>(
    topology: &'a [Top],
    before: &Positions,
    after: &Positions,
    before_remote: &BTreeMap<Endpoint, Point>,
    after_remote: &BTreeMap<Endpoint, Point>,
) -> Vec<OverlapIncrease<'a>> {
    use std::collections::BTreeSet;
    let machines: BTreeSet<_> = after_remote
        .keys()
        .filter_map(|key| match key {
            Endpoint::Remote { machine_id, .. } => Some(*machine_id),
            Endpoint::Local(_) => None,
        })
        .collect();
    let areas = |local: &Positions, remote: &BTreeMap<Endpoint, Point>| {
        let mut groups: Vec<_> = topology.iter().map(|top| top_frames(top, local)).collect();
        groups.extend(machines.iter().map(|machine_id| {
            let points = after_remote
                .keys()
                .filter_map(|key| match key {
                    Endpoint::Remote {
                        machine_id: current,
                        ..
                    } if current == machine_id => remote.get(key).copied(),
                    _ => None,
                })
                .filter(|point| point.is_bounded());
            enclosing_points(points).map(|rect| TopFrames {
                outer: Frame {
                    id: FrameId::Machine(*machine_id),
                    parent: None,
                    rect,
                },
                children: Vec::new(),
            })
        }));
        areas_from_groups(groups.len(), |_| true, |index| groups[index].as_ref(), 0.0)
    };
    let previous = areas(before, before_remote);
    areas(after, after_remote)
        .into_iter()
        .filter_map(|((first, second), after)| {
            let before = previous.get(&(first, second)).copied().unwrap_or_default();
            (after > before).then_some(OverlapIncrease {
                first,
                second,
                before,
                after,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
