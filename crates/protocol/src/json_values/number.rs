use super::{Error, ErrorKind, Limits, NormalizedJson, Result, budget::Budget, emit::Output};
use crate::raw_json::{Kind, RawJson};
/// Reads a syntax-validated JSON Number as ECMAScript binary64, retaining
/// infinity and negative zero. Caller bounds the raw input before calling.
pub fn number_semantic(raw: RawJson<'_>) -> Result<f64> {
    if raw.kind() != Kind::Number {
        return Err(Error(ErrorKind::ExpectedNumber));
    }
    raw.as_str()
        .parse::<f64>()
        .map_err(|_| Error(ErrorKind::Internal))
}
/// Native binary64 serialization. Nonfinite values become JSON null.
pub fn number(value: f64, limits: Limits) -> Result<NormalizedJson> {
    let mut budget = Budget::new(limits)?;
    let mut output = Output::new();
    emit(value, &mut output, &mut budget)?;
    Ok(output.finish(budget))
}

pub(super) fn emit(value: f64, output: &mut Output, budget: &mut Budget) -> Result<()> {
    let mut buffer = ryu_js::Buffer::new();
    output.push(
        if value.is_finite() {
            buffer.format_finite(value)
        } else {
            "null"
        },
        budget,
    )
}
