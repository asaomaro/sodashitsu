//! Research only. A 16-byte tagged union preserves pointer provenance and native Color values.
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use std::sync::Arc;

const RARE: u32 = 1 << 31;
#[derive(Clone, Debug, PartialEq, Eq)]
struct Payload {
    fg: Color,
    bg: Color,
    high_flag: bool,
    marks: Option<Vec<char>>,
    link: Option<Arc<str>>,
}

#[derive(Clone, Copy)]
union Attributes {
    inline: [Color; 2],
    rare: *const Payload,
}

#[repr(C)]
pub struct Cell {
    pub c: char,
    flags_tag: u32,
    attributes: Attributes,
}

impl Default for Cell {
    fn default() -> Self {
        Self { c: ' ', flags_tag: 0, attributes: Attributes {
            inline: [Color::Named(NamedColor::Foreground), Color::Named(NamedColor::Background)],
        } }
    }
}

impl Clone for Cell {
    fn clone(&self) -> Self {
        if self.is_rare() {
            // Every rare Cell owns one count of an Arc::into_raw allocation.
            unsafe { Arc::increment_strong_count(self.attributes.rare); }
        }
        Self { c: self.c, flags_tag: self.flags_tag, attributes: self.attributes }
    }
}

impl Drop for Cell {
    fn drop(&mut self) {
        if self.is_rare() {
            // No integer casts: the pointer retains its original Arc allocation provenance.
            unsafe { Arc::decrement_strong_count(self.attributes.rare); }
        }
    }
}

// All payload reads are immutable; mutation goes through Arc::make_mut under an exclusive Cell borrow.
unsafe impl Send for Cell {}
unsafe impl Sync for Cell {}

impl Cell {
    fn is_rare(&self) -> bool { self.flags_tag & RARE != 0 }
    fn payload(&self) -> &Payload {
        assert!(self.is_rare());
        // This shared borrow cannot outlive the Cell which owns its strong reference.
        unsafe { &*self.attributes.rare }
    }
    pub fn flags(&self) -> u32 {
        (self.flags_tag & !RARE) | if self.is_rare() && self.payload().high_flag { RARE } else { 0 }
    }
    pub fn colors(&self) -> [Color; 2] {
        if self.is_rare() { [self.payload().fg, self.payload().bg] }
        else { unsafe { self.attributes.inline } }
    }
    fn update(&mut self, change: impl FnOnce(&mut Payload)) {
        if !self.is_rare() {
            let [fg, bg] = self.colors();
            let arc = Arc::new(Payload { fg, bg, high_flag: false, marks: None, link: None });
            self.attributes = Attributes { rare: Arc::into_raw(arc) };
            self.flags_tag |= RARE;
        }
        // The guard owns the Cell's existing Arc count temporarily and restores it even on unwind.
        let pointer = unsafe { self.attributes.rare };
        let mut guard = Restore { cell: self, arc: Some(unsafe { Arc::from_raw(pointer) }) };
        change(Arc::make_mut(guard.arc.as_mut().unwrap()));
    }
    pub fn set_flags(&mut self, flags: u32) {
        let high = flags & RARE != 0;
        let low = flags & !RARE;
        if !self.is_rare() {
            self.flags_tag = low;
            if high { self.update(|payload| payload.high_flag = true); }
        } else {
            self.flags_tag = low | RARE;
            if self.payload().high_flag != high { self.update(|payload| payload.high_flag = high); }
        }
    }
    pub fn set_link(&mut self, link: Option<Arc<str>>) {
        self.update(|payload| payload.link = link);
    }
    pub fn push_mark(&mut self, c: char) {
        self.update(|payload| payload.marks.get_or_insert_with(Vec::new).push(c));
    }
}

struct Restore<'a> { cell: &'a mut Cell, arc: Option<Arc<Payload>> }
impl Drop for Restore<'_> {
    fn drop(&mut self) {
        let arc = self.arc.take().unwrap();
        if !arc.high_flag && arc.marks.is_none() && arc.link.is_none() {
            self.cell.flags_tag &= !RARE;
            self.cell.attributes = Attributes { inline: [arc.fg, arc.bg] };
        } else {
            self.cell.attributes = Attributes { rare: Arc::into_raw(arc) };
            self.cell.flags_tag |= RARE;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn common_size_and_all_flag_bits() {
        assert_eq!(std::mem::size_of::<Color>(), 4);
        assert_eq!(std::mem::size_of::<Cell>(), 16);
        let mut cell = Cell::default();
        for flags in [0, 1, 0x7fff_ffff, RARE, u32::MAX, 0] {
            cell.set_flags(flags); assert_eq!(cell.flags(), flags);
            assert_eq!(cell.colors()[0], Color::Named(NamedColor::Foreground));
        }
        assert!(!cell.is_rare());
    }
    #[test]
    fn shared_payload_isolation_drop_and_unknown_flags() {
        let link: Arc<str> = Arc::from("https://example.test");
        let mut a = Cell::default(); a.c='漢'; a.set_link(Some(link.clone())); a.set_flags(u32::MAX);
        let mut b = a.clone();
        assert_eq!(Arc::strong_count(&link), 2);
        b.push_mark('\u{301}');
        assert_eq!(Arc::strong_count(&link), 3);
        assert!(a.payload().marks.is_none());
        assert_eq!(b.payload().marks.as_deref(), Some(&['\u{301}'][..]));
        b.set_link(None); b.set_flags(7);
        drop(a); assert_eq!(Arc::strong_count(&link), 1);
        assert_eq!(b.flags(), 7); assert_eq!(b.c, '漢');
    }
    #[test]
    fn known_flags_are_local_without_unsharing_rare_attributes() {
        let mut a=Cell::default(); a.set_link(Some(Arc::from("uri"))); a.set_flags(7);
        let mut b=a.clone(); b.set_flags(31);
        assert!(std::ptr::eq(a.payload(),b.payload()));
        assert_eq!(a.flags(),7); assert_eq!(b.flags(),31);
        b.set_flags(RARE | 2);
        assert!(!std::ptr::eq(a.payload(),b.payload()));
        assert_eq!(a.flags(),7); assert_eq!(b.flags(),RARE | 2);
    }
    #[test]
    fn guard_restores_valid_arc_after_panicking_shared_mutation() {
        let mut a = Cell::default(); a.push_mark('a'); let saved = a.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            a.update(|payload| { payload.marks.as_mut().unwrap().push('b'); panic!("probe"); });
        }));
        assert!(result.is_err());
        assert_eq!(a.payload().marks.as_deref(), Some(&['a','b'][..]));
        assert_eq!(saved.payload().marks.as_deref(), Some(&['a'][..]));
    }
    #[test]
    fn cloned_cells_can_mutate_on_other_threads() {
        let mut original=Cell::default(); original.push_mark('a');
        let mut child=original.clone();
        std::thread::spawn(move || { child.push_mark('b'); assert_eq!(child.payload().marks.as_ref().unwrap().len(),2); }).join().unwrap();
        assert_eq!(original.payload().marks.as_ref().unwrap().len(),1);
    }
}
