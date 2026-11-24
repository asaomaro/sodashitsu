//! Bounded coordinates for current nodes in the local graph.
use super::{Error, Result};
use crate::{GRAPH_COORDINATE_LIMIT, MAX_PANES, graph_layout::Point};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "f64", into = "f64")]
pub(super) struct Coordinate(f64);

// Construction admits only finite coordinates, so equality is reflexive.
impl Eq for Coordinate {}

impl TryFrom<f64> for Coordinate {
    type Error = &'static str;

    fn try_from(value: f64) -> std::result::Result<Self, Self::Error> {
        if !(-GRAPH_COORDINATE_LIMIT..=GRAPH_COORDINATE_LIMIT).contains(&value) {
            return Err("graph coordinate must be finite and within ±1000000");
        }
        Ok(Self(if value == 0.0 { 0.0 } else { value }))
    }
}

impl From<Coordinate> for f64 {
    fn from(value: Coordinate) -> Self {
        value.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Position {
    pub(super) pane_id: Uuid,
    x: Coordinate,
    y: Coordinate,
}

impl Position {
    pub(super) fn from_point(pane_id: Uuid, point: Point) -> Result<Self> {
        Ok(Self {
            pane_id,
            x: Coordinate::try_from(point.x).map_err(|_| Error::Invalid)?,
            y: Coordinate::try_from(point.y).map_err(|_| Error::Invalid)?,
        })
    }

    pub(super) fn point(self) -> Point {
        Point {
            x: self.x.into(),
            y: self.y.into(),
        }
    }
}

#[derive(Serialize)]
pub struct Layout<'a> {
    pub(super) revision: u64,
    pub(super) positions: Vec<&'a Position>,
}

pub(super) fn validate(manual: &[Position], automatic: &[Position]) -> Result<()> {
    if manual.len() + automatic.len() > MAX_PANES {
        return Err(Error::Limit);
    }
    let not_sorted = |positions: &[Position]| {
        positions.iter().any(|position| position.pane_id.is_nil())
            || positions
                .windows(2)
                .any(|rows| rows[0].pane_id >= rows[1].pane_id)
    };
    if not_sorted(manual)
        || not_sorted(automatic)
        || automatic.iter().any(|position| {
            manual
                .binary_search_by_key(&position.pane_id, |row| row.pane_id)
                .is_ok()
        })
    {
        return Err(Error::Invalid);
    }
    Ok(())
}

pub(super) fn remove(positions: &mut Vec<Position>, pane_id: Uuid) {
    if let Ok(index) = positions.binary_search_by_key(&pane_id, |position| position.pane_id) {
        positions.remove(index);
    }
}

pub(super) fn edit(
    positions: &mut Vec<Position>,
    pane_id: Uuid,
    coordinates: Option<(Coordinate, Coordinate)>,
    nodes: &HashSet<Uuid>,
    changed: &mut HashSet<Uuid>,
) -> Result<()> {
    if pane_id.is_nil() || !nodes.contains(&pane_id) || !changed.insert(pane_id) {
        return Err(Error::Invalid);
    }
    let current = positions.binary_search_by_key(&pane_id, |position| position.pane_id);
    match (current, coordinates) {
        (Ok(index), Some((x, y))) => positions[index] = Position { pane_id, x, y },
        (Err(index), Some((x, y))) => positions.insert(index, Position { pane_id, x, y }),
        (Ok(index), None) => {
            positions.remove(index);
        }
        (Err(_), None) => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coordinate_admits_only_finite_bounded_values_and_normalizes_zero() {
        for invalid in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1_000_000.01,
            1_000_000.01,
        ] {
            assert!(Coordinate::try_from(invalid).is_err());
        }
        for valid in [-1_000_000.0, -17.625, 0.0, 0.125, 1_000_000.0] {
            let coordinate = Coordinate::try_from(valid).unwrap();
            assert_eq!(f64::from(coordinate), valid);
            assert_eq!(
                serde_json::from_slice::<Coordinate>(&serde_json::to_vec(&coordinate).unwrap())
                    .unwrap(),
                coordinate
            );
        }
        assert!(!f64::from(Coordinate::try_from(-0.0).unwrap()).is_sign_negative());
        for invalid in ["null", "true", "\"3.25\"", "1e300", "1e999", "NaN"] {
            assert!(serde_json::from_str::<Coordinate>(invalid).is_err());
        }
    }
}
