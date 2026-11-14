// Parameter contract: xterm.js Params.ts, Copyright (c) 2018 The xterm.js authors.
// MIT notice retained in LICENSE-xterm; storage/implementation here is independent.
//! Fixed parameter rules compatible with the recorded xterm.js Params contract.
//! Main/subparameter limits are independent; this does not replace native Params.

const LIMIT: usize = 32;
const MAX_VALUE: u32 = i32::MAX as u32;

#[derive(Debug)]
pub struct XtermParams {
    values: [u32; LIMIT],
    subs: [i32; LIMIT],
    offsets: [(u8, u8); LIMIT],
    len: usize,
    sub_len: usize,
    in_sub: bool,
    reject_digits: bool,
    reject_sub_digits: bool,
    valid: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XtermParam<'a> {
    pub value: u32,
    pub subparams: &'a [i32],
}

impl Default for XtermParams {
    fn default() -> Self {
        Self {
            values: [0; LIMIT], subs: [0; LIMIT], offsets: [(0, 0); LIMIT],
            len: 1, sub_len: 0, in_sub: false, reject_digits: false,
            reject_sub_digits: false, valid: true,
        }
    }
}

impl XtermParams {
    pub fn iter(&self) -> impl Iterator<Item = XtermParam<'_>> {
        self.values[..self.len].iter().enumerate().map(move |(i, &value)| {
            let (start, end) = self.offsets[i];
            XtermParam { value, subparams: &self.subs[start as usize..end as usize] }
        })
    }

    pub(crate) fn clear(&mut self) {
        self.len = 1;
        self.sub_len = 0;
        self.in_sub = false;
        self.reject_digits = false;
        self.reject_sub_digits = false;
        self.valid = true;
        self.values[0] = 0;
        self.offsets[0] = (0, 0);
    }

    pub(crate) fn invalidate(&mut self) { self.valid = false; }
    pub(crate) fn valid(&self) -> bool { self.valid }

    pub(crate) fn separator(&mut self) {
        self.in_sub = false;
        if self.len == LIMIT {
            self.reject_digits = true;
            return;
        }
        self.values[self.len] = 0;
        self.offsets[self.len] = (self.sub_len as u8, self.sub_len as u8);
        self.len += 1;
    }

    pub(crate) fn sub_separator(&mut self) {
        self.in_sub = true;
        if self.reject_digits || self.sub_len == LIMIT {
            self.reject_sub_digits = true;
            return;
        }
        self.subs[self.sub_len] = -1;
        self.sub_len += 1;
        self.offsets[self.len - 1].1 = self.sub_len as u8;
    }

    pub(crate) fn digit(&mut self, byte: u8) {
        if self.reject_digits || (self.in_sub && self.reject_sub_digits) { return; }
        let digit = u32::from(byte - b'0');
        if self.in_sub {
            let value = &mut self.subs[self.sub_len - 1];
            *value = if *value < 0 { digit } else {
                (*value as u32).saturating_mul(10).saturating_add(digit).min(MAX_VALUE)
            } as i32;
        } else {
            let value = &mut self.values[self.len - 1];
            *value = value.saturating_mul(10).saturating_add(digit).min(MAX_VALUE);
        }
    }
}
