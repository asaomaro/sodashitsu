use super::{GRAPH_COORDINATE_LIMIT, Point};

pub(super) const GRID: f64 = 20.0;
pub(super) const FRAME_GAP: f64 = GRID;
pub(super) const SEARCH_LIMIT: f64 = GRAPH_COORDINATE_LIMIT - 2_000.0;
const MAX_AXIS_CANDIDATES: usize = 64;

pub(super) fn snap(coordinate: f64) -> f64 {
    // JavaScript Math.round rounds a tie towards positive infinity.
    (coordinate / GRID + 0.5).floor() * GRID + 0.0
}

pub(super) fn in_search_bounds(point: Point) -> bool {
    let limits = -SEARCH_LIMIT..=SEARCH_LIMIT;
    limits.contains(&point.x) && limits.contains(&point.y)
}

fn axis(mut values: Vec<f64>) -> Vec<f64> {
    values.retain(|value| value.is_finite());
    values.sort_by(|a, b| a.abs().total_cmp(&b.abs()).then_with(|| a.total_cmp(b)));
    values.dedup_by(|a, b| *a == *b);
    values.truncate(MAX_AXIS_CANDIDATES);
    values
}

pub(super) fn ordered_points(xs: Vec<f64>, ys: Vec<f64>) -> Vec<Point> {
    let xs = axis(xs);
    let ys = axis(ys);
    let mut result = Vec::with_capacity(xs.len() * ys.len());
    for x in xs {
        result.extend(ys.iter().copied().map(|y| Point { x, y }));
    }
    result.sort_by(|a, b| {
        a.x.hypot(a.y)
            .total_cmp(&b.x.hypot(b.y))
            .then_with(|| a.y.total_cmp(&b.y))
            .then_with(|| a.x.total_cmp(&b.x))
    });
    result
}
