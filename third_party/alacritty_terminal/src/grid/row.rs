//! Defines the Row type which makes up lines in the grid.

use std::cmp::{max, min};
use std::ops::{Index, IndexMut, Range, RangeFrom, RangeFull, RangeTo, RangeToInclusive};
use std::{ptr, slice};
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

use crate::grid::GridCell;
use crate::index::Column;
use crate::term::cell::ResetDiscriminant;

/// Opaque cache identity. It is independent of row contents and never a domain entity ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RowStamp { id: u64, revision: u64 }
impl Default for RowStamp {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .expect("row cache identity exhausted");
        Self { id, revision: 0 }
    }
}
impl RowStamp {
    pub fn token(self) -> String { format!("{:x}.{:x}", self.id, self.revision) }
    fn touch(&mut self) {
        match self.revision.checked_add(1) {
            Some(next) => self.revision = next,
            None => *self = Self::default(),
        }
    }
}

/// A row in the grid. The stamp is not part of logical equality or serialization.
#[derive(Debug)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Row<T> {
    inner: Vec<T>,
    #[cfg_attr(feature = "serde", serde(skip))]
    stamp: RowStamp,

    /// Maximum number of occupied entries.
    ///
    /// This is the upper bound on the number of elements in the row, which have been modified
    /// since the last reset. All cells after this point are guaranteed to be equal.
    pub(crate) occ: usize,
}

impl<T> Default for Row<T> {
    fn default() -> Self { Self { inner: Vec::new(), stamp: RowStamp::default(), occ: 0 } }
}
impl<T: Clone> Clone for Row<T> {
    fn clone(&self) -> Self {
        Self { inner: self.inner.clone(), stamp: RowStamp::default(), occ: self.occ }
    }
}

impl<T: PartialEq> PartialEq for Row<T> {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

impl<T: Default> Row<T> {
    /// Create a new terminal row.
    ///
    /// Ideally the `template` should be `Copy` in all performance sensitive scenarios.
    pub fn new(columns: usize) -> Row<T> {
        debug_assert!(columns >= 1);

        let mut inner: Vec<T> = Vec::with_capacity(columns);

        // This is a slightly optimized version of `std::vec::Vec::resize`.
        unsafe {
            let mut ptr = inner.as_mut_ptr();

            for _ in 1..columns {
                ptr::write(ptr, T::default());
                ptr = ptr.offset(1);
            }
            ptr::write(ptr, T::default());

            inner.set_len(columns);
        }

        Row { inner, stamp: RowStamp::default(), occ: 0 }
    }

    /// Increase the number of columns in the row.
    #[inline]
    pub fn grow(&mut self, columns: usize) {
        if self.inner.len() >= columns {
            return;
        }

        self.stamp.touch();
        self.inner.resize_with(columns, T::default);
    }

    /// Reduce the number of columns in the row.
    ///
    /// This will return all non-empty cells that were removed.
    pub fn shrink(&mut self, columns: usize) -> Option<Vec<T>>
    where
        T: GridCell,
    {
        if self.inner.len() <= columns {
            return None;
        }

        self.stamp.touch();
        // Split off cells for a new row.
        let mut new_row = self.inner.split_off(columns);
        let index = new_row.iter().rposition(|c| !c.is_empty()).map_or(0, |i| i + 1);
        new_row.truncate(index);

        self.occ = min(self.occ, columns);

        if new_row.is_empty() { None } else { Some(new_row) }
    }

    /// Reset all cells in the row to the `template` cell.
    #[inline]
    pub fn reset<D>(&mut self, template: &T)
    where
        T: ResetDiscriminant<D> + GridCell,
        D: PartialEq,
    {
        self.stamp.touch();
        debug_assert!(!self.inner.is_empty());

        // Mark all cells as dirty if template cell changed.
        let len = self.inner.len();
        if self.inner[len - 1].discriminant() != template.discriminant() {
            self.occ = len;
        }

        // Reset every dirty cell in the row.
        for item in &mut self.inner[0..self.occ] {
            item.reset(template);
        }

        self.occ = 0;
    }
}

#[allow(clippy::len_without_is_empty)]
impl<T> Row<T> {
    pub fn stamp(&self) -> RowStamp { self.stamp }
    pub fn from_vec(vec: Vec<T>, occ: usize) -> Row<T> {
        Row { inner: vec, stamp: RowStamp::default(), occ }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    #[inline]
    pub fn last(&self) -> Option<&T> {
        self.inner.last()
    }

    #[inline]
    pub fn last_mut(&mut self) -> Option<&mut T> {
        self.stamp.touch();
        self.occ = self.inner.len();
        self.inner.last_mut()
    }

    #[inline]
    pub fn append(&mut self, vec: &mut Vec<T>)
    where
        T: GridCell,
    {
        self.stamp.touch();
        self.occ += vec.len();
        self.inner.append(vec);
    }

    #[inline]
    pub fn append_front(&mut self, mut vec: Vec<T>) {
        self.stamp.touch();
        self.occ += vec.len();

        vec.append(&mut self.inner);
        self.inner = vec;
    }

    /// Check if all cells in the row are empty.
    #[inline]
    pub fn is_clear(&self) -> bool
    where
        T: GridCell,
    {
        self.inner.iter().all(GridCell::is_empty)
    }

    #[inline]
    pub fn front_split_off(&mut self, at: usize) -> Vec<T> {
        self.stamp.touch();
        self.occ = self.occ.saturating_sub(at);

        let mut split = self.inner.split_off(at);
        std::mem::swap(&mut split, &mut self.inner);
        split
    }
}

impl<'a, T> IntoIterator for &'a Row<T> {
    type IntoIter = slice::Iter<'a, T>;
    type Item = &'a T;

    #[inline]
    fn into_iter(self) -> slice::Iter<'a, T> {
        self.inner.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut Row<T> {
    type IntoIter = slice::IterMut<'a, T>;
    type Item = &'a mut T;

    #[inline]
    fn into_iter(self) -> slice::IterMut<'a, T> {
        self.stamp.touch();
        self.occ = self.len();
        self.inner.iter_mut()
    }
}

impl<T> Index<Column> for Row<T> {
    type Output = T;

    #[inline]
    fn index(&self, index: Column) -> &T {
        &self.inner[index.0]
    }
}

impl<T> IndexMut<Column> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: Column) -> &mut T {
        self.stamp.touch();
        self.occ = max(self.occ, *index + 1);
        &mut self.inner[index.0]
    }
}

impl<T> Index<Range<Column>> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, index: Range<Column>) -> &[T] {
        &self.inner[(index.start.0)..(index.end.0)]
    }
}

impl<T> IndexMut<Range<Column>> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: Range<Column>) -> &mut [T] {
        self.stamp.touch();
        self.occ = max(self.occ, *index.end);
        &mut self.inner[(index.start.0)..(index.end.0)]
    }
}

impl<T> Index<RangeTo<Column>> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, index: RangeTo<Column>) -> &[T] {
        &self.inner[..(index.end.0)]
    }
}

impl<T> IndexMut<RangeTo<Column>> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: RangeTo<Column>) -> &mut [T] {
        self.stamp.touch();
        self.occ = max(self.occ, *index.end);
        &mut self.inner[..(index.end.0)]
    }
}

impl<T> Index<RangeFrom<Column>> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, index: RangeFrom<Column>) -> &[T] {
        &self.inner[(index.start.0)..]
    }
}

impl<T> IndexMut<RangeFrom<Column>> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: RangeFrom<Column>) -> &mut [T] {
        self.stamp.touch();
        self.occ = self.len();
        &mut self.inner[(index.start.0)..]
    }
}

impl<T> Index<RangeFull> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, _: RangeFull) -> &[T] {
        &self.inner[..]
    }
}

impl<T> IndexMut<RangeFull> for Row<T> {
    #[inline]
    fn index_mut(&mut self, _: RangeFull) -> &mut [T] {
        self.stamp.touch();
        self.occ = self.len();
        &mut self.inner[..]
    }
}

impl<T> Index<RangeToInclusive<Column>> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, index: RangeToInclusive<Column>) -> &[T] {
        &self.inner[..=(index.end.0)]
    }
}

impl<T> IndexMut<RangeToInclusive<Column>> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: RangeToInclusive<Column>) -> &mut [T] {
        self.stamp.touch();
        self.occ = max(self.occ, *index.end + 1);
        &mut self.inner[..=(index.end.0)]
    }
}

#[cfg(test)]
mod stamp_tests {
    use super::*;
    use crate::term::cell::Cell;
    fn changed(row: &mut Row<Cell>, f: impl FnOnce(&mut Row<Cell>)) {
        let before = row.stamp(); f(row); assert_ne!(row.stamp(), before);
    }
    #[test]
    fn cache_stamp_covers_every_mutable_access_and_value_clone_has_a_new_identity() {
        let mut row = Row::<Cell>::new(4);
        let before = row.stamp();
        let _ = row.len(); let _ = row.last(); let _ = row.is_clear();
        let _ = &row[Column(0)]; let _ = &row[Column(0)..Column(2)];
        let _ = &row[..Column(1)]; let _ = &row[Column(1)..];
        let _ = &row[..]; let _ = &row[..=Column(1)];
        let _ = (&row).into_iter().next();
        assert_eq!(row.stamp(), before);
        assert_eq!(row, row.clone()); assert_ne!(row.stamp(), row.clone().stamp());
        changed(&mut row, |r| { let _ = &mut r[Column(0)]; });
        changed(&mut row, |r| { let _ = &mut r[Column(0)..Column(2)]; });
        changed(&mut row, |r| { let _ = &mut r[..Column(2)]; });
        changed(&mut row, |r| { let _ = &mut r[Column(1)..]; });
        changed(&mut row, |r| { let _ = &mut r[..]; });
        changed(&mut row, |r| { let _ = &mut r[..=Column(1)]; });
        changed(&mut row, |r| { let _ = r.last_mut(); });
        changed(&mut row, |r| { let _ = r.into_iter().next(); });
        changed(&mut row, |r| r.grow(5));
        changed(&mut row, |r| { r.shrink(4); });
        changed(&mut row, |r| r.reset(&Cell::default()));
        changed(&mut row, |r| r.append(&mut vec![Cell::default()]));
        changed(&mut row, |r| r.append_front(vec![Cell::default()]));
        changed(&mut row, |r| { r.front_split_off(1); });
        assert_ne!(Row::<Cell>::default().stamp(), Row::<Cell>::from_vec(vec![],0).stamp());
    }
    #[test]
    fn revision_rollover_never_reuses_a_cache_identity() {
        let mut stamp = RowStamp::default(); stamp.revision = u64::MAX;
        let before = stamp; stamp.touch(); assert_ne!(stamp.id,before.id);
        assert_eq!(stamp.revision,0);
    }
    #[cfg(feature = "serde")]
    #[test]
    fn logical_serde_excludes_stamp_and_deserialization_gets_a_new_identity() {
        let row=Row::<Cell>::new(2);
        let json=serde_json::to_string(&row).unwrap(); assert!(!json.contains("stamp"));
        let restored: Row<Cell>=serde_json::from_str(&json).unwrap();
        assert_eq!(row,restored); assert_ne!(row.stamp(),restored.stamp());
    }
}
