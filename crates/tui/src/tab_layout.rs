//! Calculate cell rectangles from a validated tab split tree.
use crate::screen::Size;
use sodashitsu_domain::{Direction, Layout};
use uuid::Uuid;

const MIN_SIDE: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    pub(crate) column: usize,
    pub(crate) row: usize,
    pub(crate) width: usize,
    pub(crate) height: usize,
}

impl Area {
    pub(crate) fn can_show_content(self) -> bool {
        self.width != 0 && self.height >= 2
    }

    /// True when the pane rectangle is large enough for a full 4-sided TypeScript `frame.ts` border
    /// and borders are enabled (`always`, or `auto` when more than one pane is visible).
    pub(crate) fn has_full_frame(self) -> bool {
        let mode = crate::screen::pane_borders_mode();
        self.width >= 4
            && self.height >= 4
            && (mode == 0 || (mode == 1 && !crate::screen::is_single_pane_tab()))
    }

    /// Inner terminal body rectangle inside the pane frame.
    pub(crate) fn pane_body(self) -> Area {
        if self.has_full_frame() {
            Area {
                column: self.column + 1,
                row: self.row + 1,
                width: self.width - 2,
                height: self.height - 2,
            }
        } else {
            Area {
                row: self.row + 1,
                height: self.height.saturating_sub(1),
                ..self
            }
        }
    }

    /// Inner terminal body rectangle reserving 1 bottom row for the per-pane statusline when active.
    pub(crate) fn pane_body_with_statusline(self, statusline: bool) -> Area {
        let mut inner = self.pane_body();
        if statusline && inner.height >= 2 && inner.width >= 8 {
            inner.height -= 1;
        }
        inner
    }

    /// Row index for the per-pane statusline (bottom row of `pane_body`), if enabled and space permits.
    pub(crate) fn statusline_row(self, statusline: bool) -> Option<usize> {
        let inner = self.pane_body();
        if statusline && inner.height >= 2 && inner.width >= 8 {
            Some(inner.row + inner.height - 1)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PaneBox {
    pub(crate) pane: Uuid,
    pub(crate) area: Area,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Divider {
    pub(crate) split_id: Uuid,
    pub(crate) direction: Direction,
    pub(crate) x: usize,
    pub(crate) y: usize,
    pub(crate) len: usize,
    pub(crate) area: Area,
    pub(crate) has_gap: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropZone {
    Left,
    Right,
    Up,
    Down,
    Center,
}

pub(crate) fn drop_zone_at(area: Area, x: usize, y: usize) -> DropZone {
    let rx = x.saturating_sub(area.column) as f64 / area.width.max(1) as f64;
    let ry = y.saturating_sub(area.row) as f64 / area.height.max(1) as f64;
    let edge = 0.30;
    let dl = rx;
    let dr = 1.0 - rx;
    let dt = ry;
    let db = 1.0 - ry;
    let min = dl.min(dr).min(dt).min(db);
    if min > edge {
        DropZone::Center
    } else if (min - dl).abs() < f64::EPSILON {
        DropZone::Left
    } else if (min - dr).abs() < f64::EPSILON {
        DropZone::Right
    } else if (min - dt).abs() < f64::EPSILON {
        DropZone::Up
    } else {
        DropZone::Down
    }
}

pub(crate) fn dividers_in(layout: &Layout, zoom: Option<Uuid>, area: Area) -> Vec<Divider> {
    if zoom.is_some() {
        return Vec::new();
    }
    let mut out = Vec::new();
    collect_dividers(layout, area, &mut out);
    out
}

pub(crate) fn divider_at(dividers: &[Divider], x: usize, y: usize) -> Option<Divider> {
    dividers.iter().copied().find(|d| match d.direction {
        Direction::Right => {
            let hit_x = if d.has_gap {
                x == d.x || x == d.x.saturating_sub(1)
            } else {
                x == d.x.saturating_sub(1)
            };
            hit_x && y >= d.y && y < d.y + d.len
        }
        Direction::Down => {
            let hit_y = if d.has_gap {
                y == d.y || y == d.y.saturating_sub(1)
            } else {
                y == d.y.saturating_sub(1)
            };
            hit_y && x >= d.x && x < d.x + d.len
        }
    })
}

fn collect_dividers(tree: &Layout, area: Area, out: &mut Vec<Divider>) {
    if let Layout::Split {
        id,
        direction,
        ratio,
        first,
        second,
    } = tree
    {
        let gap = usize::from(crate::screen::pane_gaps_enabled());
        let (a, b, div) = match direction {
            Direction::Right => {
                let g = if area.width > MIN_SIDE * 2 + gap { gap } else { 0 };
                let first_w = split_size(area.width - g, *ratio);
                let div = Divider {
                    split_id: *id,
                    direction: *direction,
                    x: area.column + first_w,
                    y: area.row,
                    len: area.height,
                    area,
                    has_gap: g > 0,
                };
                (
                    Area {
                        width: first_w,
                        ..area
                    },
                    Area {
                        column: area.column + first_w + g,
                        width: area.width - first_w - g,
                        ..area
                    },
                    div,
                )
            }
            Direction::Down => {
                let g = if area.height > MIN_SIDE * 2 + gap { gap } else { 0 };
                let first_h = split_size(area.height - g, *ratio);
                let div = Divider {
                    split_id: *id,
                    direction: *direction,
                    x: area.column,
                    y: area.row + first_h,
                    len: area.width,
                    area,
                    has_gap: g > 0,
                };
                (
                    Area {
                        height: first_h,
                        ..area
                    },
                    Area {
                        row: area.row + first_h + g,
                        height: area.height - first_h - g,
                        ..area
                    },
                    div,
                )
            }
        };
        out.push(div);
        collect_dividers(first, a, out);
        collect_dividers(second, b, out);
    }
}

/// Find the innermost enclosing split of `pane_id` matching `direction`, returning `(split_id, ratio)`.
pub(crate) fn find_enclosing_split(
    tree: &Layout,
    pane_id: Uuid,
    direction: Direction,
) -> Option<(Uuid, f64)> {
    fn contains(tree: &Layout, pane_id: Uuid) -> bool {
        match tree {
            Layout::Pane { pane_id: id } => *id == pane_id,
            Layout::Split { first, second, .. } => {
                contains(first, pane_id) || contains(second, pane_id)
            }
        }
    }
    match tree {
        Layout::Pane { .. } => None,
        Layout::Split {
            id,
            direction: dir,
            ratio,
            first,
            second,
        } => {
            let child = if contains(first, pane_id) {
                find_enclosing_split(first, pane_id, direction)
            } else if contains(second, pane_id) {
                find_enclosing_split(second, pane_id, direction)
            } else {
                return None;
            };
            child.or_else(|| (*dir == direction).then_some((*id, *ratio)))
        }
    }
}

pub(crate) fn arrange(layout: &Layout, zoom: Option<Uuid>, size: Size) -> Vec<PaneBox> {
    let area = Area {
        column: 0,
        row: 1,
        width: size.columns,
        height: size.rows.saturating_sub(1),
    };
    arrange_in(layout, zoom, area)
}

pub(crate) fn arrange_in(layout: &Layout, zoom: Option<Uuid>, area: Area) -> Vec<PaneBox> {
    if let Some(pane) = zoom {
        return vec![PaneBox { pane, area }];
    }
    let mut panes = Vec::new();
    divide(layout, area, &mut panes);
    panes
}

pub(crate) const SIDEBAR_WIDTH: usize = 24;
pub(crate) const COLLAPSED_SIDEBAR_WIDTH: usize = 3;

pub(crate) fn chrome_regions(size: Size) -> (Option<Area>, Area, Option<usize>) {
    let footer_row = if size.rows >= 12 && crate::screen::system_footer_enabled() {
        Some(size.rows - 1)
    } else {
        None
    };
    let body_height = size
        .rows
        .saturating_sub(1 + usize::from(footer_row.is_some()));
    let sidebar_height = size.rows.saturating_sub(usize::from(footer_row.is_some()));
    if size.columns >= 80 && crate::screen::sidebar_enabled() {
        let width = crate::screen::sidebar_width()
            .min(size.columns.saturating_sub(40))
            .max(14);
        let sidebar = Area {
            column: 0,
            row: 0,
            width,
            height: sidebar_height,
        };
        let main = Area {
            column: width,
            row: 1,
            width: size.columns.saturating_sub(width),
            height: body_height,
        };
        (Some(sidebar), main, footer_row)
    } else if size.columns >= 60 && !crate::screen::sidebar_enabled() {
        let sidebar = Area {
            column: 0,
            row: 0,
            width: COLLAPSED_SIDEBAR_WIDTH,
            height: sidebar_height,
        };
        let main = Area {
            column: COLLAPSED_SIDEBAR_WIDTH,
            row: 1,
            width: size.columns.saturating_sub(COLLAPSED_SIDEBAR_WIDTH),
            height: body_height,
        };
        (Some(sidebar), main, footer_row)
    } else {
        let main = Area {
            column: 0,
            row: 1,
            width: size.columns,
            height: body_height,
        };
        (None, main, footer_row)
    }
}

fn divide(tree: &Layout, area: Area, panes: &mut Vec<PaneBox>) {
    match tree {
        Layout::Pane { pane_id } => panes.push(PaneBox {
            pane: *pane_id,
            area,
        }),
        Layout::Split {
            direction,
            ratio,
            first,
            second,
            ..
        } => {
            let gap = usize::from(crate::screen::pane_gaps_enabled());
            let (a, b) = match direction {
                Direction::Right => {
                    let g = if area.width > MIN_SIDE * 2 + gap { gap } else { 0 };
                    let first = split_size(area.width - g, *ratio);
                    (
                        Area {
                            width: first,
                            ..area
                        },
                        Area {
                            column: area.column + first + g,
                            width: area.width - first - g,
                            ..area
                        },
                    )
                }
                Direction::Down => {
                    let g = if area.height > MIN_SIDE * 2 + gap { gap } else { 0 };
                    let first = split_size(area.height - g, *ratio);
                    (
                        Area {
                            height: first,
                            ..area
                        },
                        Area {
                            row: area.row + first + g,
                            height: area.height - first - g,
                            ..area
                        },
                    )
                }
            };
            divide(first, a, panes);
            divide(second, b, panes);
        }
    }
}

fn split_size(total: usize, ratio: f64) -> usize {
    let minimum = MIN_SIDE.min(total / 2);
    ((total as f64 * ratio).round() as usize).clamp(minimum, total - minimum)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested_layout() -> Layout {
        let leaf = |id| Layout::Pane {
            pane_id: Uuid::from_u128(id),
        };
        Layout::Split {
            id: Uuid::from_u128(10),
            direction: Direction::Right,
            ratio: 0.41,
            first: Box::new(leaf(1)),
            second: Box::new(Layout::Split {
                id: Uuid::from_u128(11),
                direction: Direction::Down,
                ratio: 0.35,
                first: Box::new(leaf(2)),
                second: Box::new(leaf(3)),
            }),
        }
    }

    #[test]
    fn splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header() {
        let boxes = arrange(
            &nested_layout(),
            None,
            Size {
                columns: 39,
                rows: 20,
            },
        );
        let areas = boxes
            .into_iter()
            .map(|entry| {
                (
                    entry.pane.as_u128(),
                    entry.area.column,
                    entry.area.row,
                    entry.area.width,
                    entry.area.height,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            areas,
            [(1, 0, 1, 16, 19), (2, 16, 1, 23, 7), (3, 16, 8, 23, 12)]
        );
    }

    #[test]
    fn zoom_uses_the_entire_grid_and_tiny_regions_never_underflow() {
        let layout = nested_layout();
        let zoom = Uuid::from_u128(2);
        let boxes = arrange(
            &layout,
            Some(zoom),
            Size {
                columns: 26,
                rows: 3,
            },
        );
        assert_eq!(
            boxes,
            [PaneBox {
                pane: zoom,
                area: Area {
                    column: 0,
                    row: 1,
                    width: 26,
                    height: 2
                }
            }]
        );
        assert!(boxes[0].area.can_show_content());
        assert!(
            arrange(
                &layout,
                None,
                Size {
                    columns: 1,
                    rows: 1
                }
            )
            .into_iter()
            .all(|entry| !entry.area.can_show_content())
        );
    }
}
