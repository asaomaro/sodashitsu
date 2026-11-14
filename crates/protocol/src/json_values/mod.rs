//! ECMAScript JSON wire output. Native handlers must inspect RawJson semantics
//! before serialization: nonfinite Number values become null only on the wire.
mod budget;
mod emit;
mod index;
mod number;
mod sort;
mod walk;
use crate::raw_json::{Utf16String, quote_units};
pub use number::{number, number_semantic};
use std::fmt;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub input_bytes: usize,
    pub output_bytes: usize,
    pub scratch_bytes: usize,
    pub work_units: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            input_bytes: 4 * 1024 * 1024,
            output_bytes: 8 * 1024 * 1024,
            scratch_bytes: 64 * 1024 * 1024,
            work_units: 512 * 1024 * 1024,
        }
    }
}
impl Limits {
    pub fn outbound() -> Self {
        Self {
            input_bytes: 8 * 1024 * 1024,
            output_bytes: 8 * 1024 * 1024 - 1,
            ..Self::default()
        }
    }
    pub fn validate(self) -> Result<()> {
        if self.input_bytes > 0x3fff_ffff
            || self.output_bytes > isize::MAX as usize
            || self.scratch_bytes > isize::MAX as usize
        {
            return Err(Error(ErrorKind::InvalidLimits));
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    InvalidJson,
    InvalidLimits,
    ExpectedNumber,
    InputLimit,
    OutputLimit,
    ScratchLimit,
    WorkLimit,
    Allocation,
    Internal,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error(pub ErrorKind);
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "JSON wire processing failed: {:?}", self.0)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub work_units: u64,
    pub peak_scratch_bytes: usize,
    pub containers: usize,
    pub max_depth: usize,
    pub output_bytes: usize,
}
/// Owns completed compact JSON. No partial output is exposed on an error.
pub struct NormalizedJson {
    text: Box<str>,
    stats: Stats,
}
impl NormalizedJson {
    pub fn as_str(&self) -> &str {
        &self.text
    }
    pub fn into_string(self) -> String {
        self.text.into()
    }
    pub fn stats(&self) -> Stats {
        self.stats
    }
}
impl fmt::Debug for NormalizedJson {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NormalizedJson")
            .field("stats", &self.stats)
            .finish_non_exhaustive()
    }
}
/// Quotes a borrowed native UTF16 value. Its existing storage is caller-owned;
/// output/work budgets bound this call. input_bytes applies to encoded JSON APIs.
pub fn quote(value: &Utf16String, limits: Limits) -> Result<NormalizedJson> {
    let mut budget = budget::Budget::new(limits)?;
    let mut output = emit::Output::new();
    quote_units(value.units().iter().copied(), |part| {
        output.push(part, &mut budget)
    })?;
    Ok(output.finish(budget))
}

/// Serializes syntax-validated JSON values to an ECMAScript-compatible wire form.
pub fn normalize(raw: crate::raw_json::RawJson<'_>, limits: Limits) -> Result<NormalizedJson> {
    let budget = budget::Budget::new(limits)?;
    if raw.as_str().len() > limits.input_bytes {
        return Err(Error(ErrorKind::InputLimit));
    }
    walk::walk(raw, budget)
}
pub fn normalize_text(text: &str, limits: Limits) -> Result<NormalizedJson> {
    let mut budget = budget::Budget::new(limits)?;
    if text.len() > limits.input_bytes {
        return Err(Error(ErrorKind::InputLimit));
    }
    budget.charge(text.len())?;
    let validation = text.len().max(8);
    budget.reserve(validation)?;
    let raw = crate::raw_json::parse_raw(text).map_err(|_| Error(ErrorKind::InvalidJson))?;
    budget.release(validation)?;
    walk::walk(raw, budget)
}

/// Quotes a borrowed native UTF8 string without allocating an intermediate UTF16 value.
pub fn quote_text(value: &str, limits: Limits) -> Result<NormalizedJson> {
    let mut budget = budget::Budget::new(limits)?;
    let mut output = emit::Output::new();
    quote_units(value.encode_utf16(), |part| output.push(part, &mut budget))?;
    Ok(output.finish(budget))
}
