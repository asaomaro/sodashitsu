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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PaneBox {
    pub(crate) pane: Uuid,
    pub(crate) area: Area,
}

pub(crate) fn arrange(layout: &Layout, zoom: Option<Uuid>, size: Size) -> Vec<PaneBox> {
    let area = Area {
        column: 0,
        row: 1,
        width: size.columns,
        height: size.rows.saturating_sub(1),
    };
    if let Some(pane) = zoom {
        return vec![PaneBox { pane, area }];
    }
    let mut panes = Vec::new();
    divide(layout, area, &mut panes);
    panes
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
            let (a, b) = match direction {
                Direction::Right => {
                    let first = split_size(area.width, *ratio);
                    (
                        Area {
                            width: first,
                            ..area
                        },
                        Area {
                            column: area.column + first,
                            width: area.width - first,
                            ..area
                        },
                    )
                }
                Direction::Down => {
                    let first = split_size(area.height, *ratio);
                    (
                        Area {
                            height: first,
                            ..area
                        },
                        Area {
                            row: area.row + first,
                            height: area.height - first,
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
