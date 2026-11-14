// SPDX-License-Identifier: Apache-2.0
//! Private Cell representation. Logical flags and serde must never expose the storage tag.
#![deny(unsafe_op_in_unsafe_fn)]

use std::sync::Arc;

use super::{CellExtra, Flags};
use crate::vte::ansi::{Color, NamedColor};

const RARE: u32 = 1 << 31;

#[derive(Clone)]
struct RareData {
    fg: Color,
    bg: Color,
    high_flag: bool,
    extra: Option<CellExtra>,
}

#[derive(Clone, Copy)]
union Attributes {
    inline: [Color; 2],
    rare: *const RareData,
}

/// Common cells contain their native colors and flags inline, without a heap allocation.
///
/// INVARIANTS:
/// - tag clear: `inline` is initialized and lower 31 flags are logical values.
/// - tag set: `rare` came from Arc::into_raw and this Cell owns exactly one strong count.
/// - logical flag 31 is stored in RareData, independently of the tag.
/// - only Restore temporarily owns the Cell's count; its exclusive borrow hides the old pointer.
/// - no integer/pointer conversion, Copy Cell, physical serde, or shared payload mutation.
#[repr(C)]
pub struct Cell {
    pub c: char,
    flags_tag: u32,
    attributes: Attributes,
}

// RareData is immutable while shared; Arc::make_mut requires the exclusive Cell borrow.
// These concrete bounds also fail compilation if a future payload field stops being Send/Sync.
unsafe impl Send for Cell where RareData: Send + Sync {}
unsafe impl Sync for Cell where RareData: Send + Sync {}

impl Default for Cell {
    #[inline]
    fn default() -> Self {
        Self::from_parts(
            ' ',
            Color::Named(NamedColor::Foreground),
            Color::Named(NamedColor::Background),
            Flags::empty(),
            None,
        )
    }
}

impl Clone for Cell {
    #[inline]
    fn clone(&self) -> Self {
        if self.is_rare() {
            // SAFETY: the tag proves a live Arc allocation; the new Cell owns the added count.
            unsafe { Arc::increment_strong_count(self.attributes.rare) };
        }
        Self {
            c: self.c,
            flags_tag: self.flags_tag,
            attributes: self.attributes,
        }
    }
}

impl Drop for Cell {
    #[inline]
    fn drop(&mut self) {
        if self.is_rare() {
            // SAFETY: release precisely this Cell's owned count, never the logical high flag.
            unsafe { Arc::decrement_strong_count(self.attributes.rare) };
        }
    }
}

impl Cell {
    #[inline]
    fn is_rare(&self) -> bool {
        self.flags_tag & RARE != 0
    }

    #[inline]
    fn data(&self) -> &RareData {
        debug_assert!(self.is_rare());
        // SAFETY: all callers checked the tag. The returned borrow is bounded by this owning Cell.
        unsafe { &*self.attributes.rare }
    }

    #[inline]
    pub(super) fn from_parts(
        c: char,
        fg: Color,
        bg: Color,
        flags: Flags,
        extra: Option<CellExtra>,
    ) -> Self {
        let high_flag = flags.bits() & RARE != 0;
        if high_flag || extra.is_some() {
            let data = Arc::new(RareData {
                fg,
                bg,
                high_flag,
                extra,
            });
            Self {
                c,
                flags_tag: flags.bits() | RARE,
                attributes: Attributes {
                    rare: Arc::into_raw(data),
                },
            }
        } else {
            Self {
                c,
                flags_tag: flags.bits(),
                attributes: Attributes { inline: [fg, bg] },
            }
        }
    }

    #[inline]
    pub fn fg(&self) -> Color {
        if self.is_rare() {
            self.data().fg
        } else {
            // SAFETY: a clear tag denotes the initialized inline variant.
            unsafe { self.attributes.inline[0] }
        }
    }

    #[inline]
    pub fn bg(&self) -> Color {
        if self.is_rare() {
            self.data().bg
        } else {
            // SAFETY: a clear tag denotes the initialized inline variant.
            unsafe { self.attributes.inline[1] }
        }
    }

    #[inline]
    pub fn flags(&self) -> Flags {
        let high = if self.is_rare() && self.data().high_flag {
            RARE
        } else {
            0
        };
        Flags::from_bits_retain((self.flags_tag & !RARE) | high)
    }

    #[inline]
    pub fn set_flags(&mut self, flags: Flags) {
        let low = flags.bits() & !RARE;
        let high = flags.bits() & RARE != 0;
        if self.is_rare() {
            self.flags_tag = low | RARE;
            if self.data().high_flag != high {
                self.with_data(|data| data.high_flag = high);
            }
        } else {
            self.flags_tag = low;
            if high {
                self.with_data(|data| data.high_flag = true);
            }
        }
    }

    #[inline]
    pub fn insert_flags(&mut self, flags: Flags) {
        let mut updated = self.flags();
        updated.insert(flags);
        self.set_flags(updated);
    }

    #[inline]
    pub fn remove_flags(&mut self, flags: Flags) {
        let mut updated = self.flags();
        updated.remove(flags);
        self.set_flags(updated);
    }

    #[inline]
    pub fn set_fg(&mut self, fg: Color) {
        if self.fg() == fg {
            return;
        }
        if self.is_rare() {
            self.with_data(|data| data.fg = fg);
        } else {
            // SAFETY: exclusive access and a clear tag guarantee a valid inline color array.
            unsafe { self.attributes.inline[0] = fg };
        }
    }

    #[inline]
    pub fn set_bg(&mut self, bg: Color) {
        if self.bg() == bg {
            return;
        }
        if self.is_rare() {
            self.with_data(|data| data.bg = bg);
        } else {
            // SAFETY: exclusive access and a clear tag guarantee a valid inline color array.
            unsafe { self.attributes.inline[1] = bg };
        }
    }

    #[inline]
    pub(super) fn extra(&self) -> Option<&CellExtra> {
        if self.is_rare() {
            self.data().extra.as_ref()
        } else {
            None
        }
    }

    fn with_data(&mut self, change: impl FnOnce(&mut RareData)) {
        if !self.is_rare() {
            // SAFETY: a clear tag denotes the initialized inline variant.
            let [fg, bg] = unsafe { self.attributes.inline };
            let data = Arc::new(RareData {
                fg,
                bg,
                high_flag: false,
                extra: None,
            });
            self.attributes = Attributes {
                rare: Arc::into_raw(data),
            };
            self.flags_tag |= RARE;
        }
        // SAFETY: transfer this Cell's one strong count into an RAII guard. While the guard owns
        // it, its exclusive Cell borrow prevents every safe access to the temporarily old pointer.
        let pointer = unsafe { self.attributes.rare };
        let mut restore = Restore {
            cell: self,
            data: Some(unsafe { Arc::from_raw(pointer) }),
        };
        change(Arc::make_mut(
            restore.data.as_mut().expect("owned Cell count"),
        ));
    }

    pub(super) fn with_extra(&mut self, change: impl FnOnce(&mut Option<CellExtra>)) {
        self.with_data(|data| change(&mut data.extra));
    }

    pub(super) fn replace_extra(&mut self, extra: Option<CellExtra>) {
        if self.extra().is_none() && extra.is_none() {
            return;
        }
        if extra.is_none() && self.flags().bits() & RARE == 0 {
            // Do not clone a shared combining vector just to clear it.
            *self = Self::from_parts(self.c, self.fg(), self.bg(), self.flags(), None);
        } else {
            self.with_data(|data| data.extra = extra);
        }
    }

    pub(in crate::term) fn copy_extra_from(&mut self, source: &Self) {
        if source.extra().is_none() {
            self.replace_extra(None);
        } else if self.fg() == source.fg()
            && self.bg() == source.bg()
            && (self.flags().bits() ^ source.flags().bits()) & RARE == 0
        {
            let character = self.c;
            let flags = self.flags();
            let mut replacement = source.clone();
            replacement.c = character;
            replacement.set_flags(flags);
            *self = replacement;
        } else {
            self.replace_extra(source.extra().cloned());
        }
    }
}

/// Reinstates exactly the moved Arc count, including when mutation/clone unwinds.
struct Restore<'a> {
    cell: &'a mut Cell,
    data: Option<Arc<RareData>>,
}

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        let data = self.data.take().expect("one guard owns one Cell count");
        let low = self.cell.flags_tag & !RARE;
        if !data.high_flag && data.extra.is_none() {
            self.cell.attributes = Attributes {
                inline: [data.fg, data.bg],
            };
            self.cell.flags_tag = low;
            // The local Arc releases the moved count after the colors are copied.
        } else {
            self.cell.attributes = Attributes {
                rare: Arc::into_raw(data),
            };
            self.cell.flags_tag = low | RARE;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Weak;

    use super::*;
    use crate::term::cell::Hyperlink;
    use crate::vte::ansi::Rgb;

    fn extra() -> CellExtra {
        CellExtra {
            zerowidth: vec!['\u{301}'],
            underline_color: Some(Color::Spec(Rgb { r: 1, g: 2, b: 3 })),
            hyperlink: Some(Hyperlink::new(
                Some("test"),
                "https://example.test".to_owned(),
            )),
        }
    }

    fn rich() -> Cell {
        Cell::from_parts(
            '漢',
            Color::Indexed(255),
            Color::Indexed(17),
            Flags::BOLD,
            Some(extra()),
        )
    }

    fn weak(cell: &Cell) -> Weak<RareData> {
        // SAFETY: add a temporary count to inspect this live allocation without taking Cell's count.
        let arc = unsafe {
            let pointer = cell.attributes.rare;
            Arc::increment_strong_count(pointer);
            Arc::from_raw(pointer)
        };
        Arc::downgrade(&arc)
    }

    #[test]
    fn common_cells_are_16_bytes_and_keep_native_color_values() {
        assert_eq!(std::mem::size_of::<Color>(), 4);
        assert_eq!(std::mem::size_of::<Cell>(), 16);
        let mut cell = Cell::default();
        for index in 0..=255 {
            cell.set_fg(Color::Indexed(index));
            cell.set_bg(Color::Spec(Rgb {
                r: index,
                g: 255 - index,
                b: 17,
            }));
            assert_eq!(cell.fg(), Color::Indexed(index));
            assert_eq!(
                cell.bg(),
                Color::Spec(Rgb {
                    r: index,
                    g: 255 - index,
                    b: 17
                })
            );
            assert!(!cell.is_rare());
        }
    }

    #[test]
    fn all_32_flag_bits_survive_promotion_clone_and_demotion() {
        let mut cell = Cell::default();
        for bits in (0..32)
            .map(|bit| 1 << bit)
            .chain([u32::MAX, 0x5555_5555, 0xaaaa_aaaa, 0])
        {
            cell.set_flags(Flags::from_bits_retain(bits));
            assert_eq!(cell.flags().bits(), bits);
            assert_eq!(cell.clone().flags().bits(), bits);
        }
        assert!(!cell.is_rare());
        assert_eq!(cell.bg(), Color::Named(NamedColor::Background));
    }

    #[test]
    fn known_flags_stay_local_without_cloning_extra_data() {
        let original = rich();
        let mut copy = original.clone();
        let pointer = original.data() as *const _;
        copy.insert_flags(Flags::EXPLICIT_SPACE | Flags::WIDE_CHAR);
        copy.remove_flags(Flags::BOLD);
        assert_eq!(copy.data() as *const _, pointer);
        assert_eq!(original.flags(), Flags::BOLD);
        assert_eq!(copy.flags(), Flags::EXPLICIT_SPACE | Flags::WIDE_CHAR);
        assert_eq!(copy.flags().bits() & RARE, 0);
        copy.set_flags(Flags::from_bits_retain(u32::MAX));
        copy.remove_flags(Flags::BOLD);
        assert_eq!(copy.flags().bits(), u32::MAX & !Flags::BOLD.bits());
    }

    #[test]
    fn copy_on_write_isolates_colors_marks_and_high_flags() {
        let original = rich();
        let mut copy = original.clone();
        copy.set_fg(Color::Named(NamedColor::Red));
        copy.set_bg(Color::Named(NamedColor::Blue));
        copy.with_extra(|slot| slot.as_mut().unwrap().zerowidth.push('\u{308}'));
        copy.insert_flags(Flags::from_bits_retain(RARE));
        assert_eq!(original.fg(), Color::Indexed(255));
        assert_eq!(original.bg(), Color::Indexed(17));
        assert_eq!(original.extra().unwrap().zerowidth, ['\u{301}']);
        assert_eq!(original.flags(), Flags::BOLD);
        assert_eq!(copy.extra().unwrap().zerowidth, ['\u{301}', '\u{308}']);
        assert_eq!(copy.flags().bits(), Flags::BOLD.bits() | RARE);
    }

    #[test]
    fn each_clone_releases_its_own_count() {
        let original = rich();
        let weak = weak(&original);
        let copies: Vec<_> = (0..64).map(|_| original.clone()).collect();
        drop(original);
        assert!(weak.upgrade().is_some());
        drop(copies);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn none_and_some_empty_are_distinct_and_clearing_can_demote() {
        let mut cell = Cell::default();
        cell.replace_extra(Some(CellExtra::default()));
        assert!(cell.is_rare());
        assert!(cell.extra().unwrap().zerowidth.is_empty());
        let weak = weak(&cell);
        cell.replace_extra(None);
        assert!(cell.extra().is_none());
        assert!(!cell.is_rare());
        assert!(weak.upgrade().is_none());
        cell.set_flags(Flags::from_bits_retain(RARE));
        cell.replace_extra(None);
        assert!(cell.is_rare());
        assert!(cell.extra().is_none());
        assert_eq!(cell.flags().bits(), RARE);
    }

    #[test]
    fn restore_guard_recovers_after_panicking_shared_mutation() {
        let mut cell = rich();
        let saved = cell.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            cell.with_extra(|slot| {
                slot.as_mut().unwrap().zerowidth.push('x');
                panic!("controlled mutation unwind");
            });
        }));
        assert!(result.is_err());
        assert_eq!(cell.extra().unwrap().zerowidth, ['\u{301}', 'x']);
        assert_eq!(saved.extra().unwrap().zerowidth, ['\u{301}']);
        assert_eq!(cell.flags(), Flags::BOLD);
    }

    #[test]
    fn weak_dissociation_and_panicking_demotion_restore_valid_storage() {
        let mut cell = rich();
        let before = weak(&cell);
        cell.with_extra(|slot| slot.as_mut().unwrap().zerowidth.push('x'));
        // Arc::make_mut can move a uniquely owned payload when Weak references exist.
        assert!(before.upgrade().is_none());
        assert_eq!(cell.extra().unwrap().zerowidth, ['\u{301}', 'x']);
        let moved = weak(&cell);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            cell.with_extra(|slot| {
                *slot = None;
                panic!("controlled demotion unwind");
            });
        }));
        assert!(result.is_err());
        assert!(!cell.is_rare());
        assert!(moved.upgrade().is_none());
        assert_eq!(cell.c, '漢');
        assert_eq!(cell.flags(), Flags::BOLD);
        assert_eq!(cell.fg(), Color::Indexed(255));
        assert_eq!(cell.bg(), Color::Indexed(17));
    }

    #[test]
    fn extra_only_restore_preserves_character_colors_and_full_flags() {
        let source = rich();
        let mut target = Cell::from_parts('z', source.fg(), source.bg(), Flags::ITALIC, None);
        target.copy_extra_from(&source);
        assert_eq!(target.c, 'z');
        assert_eq!(target.flags(), Flags::ITALIC);
        assert_eq!(target.extra(), source.extra());
        assert!(std::ptr::eq(target.data(), source.data()));
        target.set_fg(Color::Named(NamedColor::Blue));
        target.set_flags(Flags::from_bits_retain(RARE | 7));
        target.copy_extra_from(&source);
        assert_eq!(target.c, 'z');
        assert_eq!(target.fg(), Color::Named(NamedColor::Blue));
        assert_eq!(target.flags().bits(), RARE | 7);
        assert_eq!(target.extra(), source.extra());
    }

    #[test]
    fn cross_thread_mutation_does_not_change_shared_payload() {
        fn send_sync<T: Send + Sync>() {}
        send_sync::<Cell>();
        let original = rich();
        let mut copy = original.clone();
        std::thread::spawn(move || {
            copy.with_extra(|slot| slot.as_mut().unwrap().zerowidth.push('x'));
            assert_eq!(copy.extra().unwrap().zerowidth.len(), 2);
        })
        .join()
        .unwrap();
        assert_eq!(original.extra().unwrap().zerowidth.len(), 1);
    }
}
