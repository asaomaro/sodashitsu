//! Completed JSON payloads only. Does not authorize a request or alter bad-lines.
use crate::{
    flow::{Delivery, Enqueued, InvalidLine, OUT_QUEUE_BYTES, Outbox},
    request::{RequestError, RequestId},
};
use sodashitsu_protocol::{
    json_values::{self, Error, ErrorKind, Limits, NormalizedJson, Result, Stats},
    raw_json::{RawJson, Utf16String},
};
/// No LF is stored; the existing outbox/transport adds and charges it once.
pub struct ReplyLine {
    text: Box<str>,
    stats: Stats,
}
impl std::fmt::Debug for ReplyLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReplyLine")
            .field("stats", &self.stats)
            .finish_non_exhaustive()
    }
}
impl ReplyLine {
    pub fn as_str(&self) -> &str {
        &self.text
    }
    pub fn into_string(self) -> String {
        self.text.into()
    }
    pub fn stats(&self) -> Stats {
        self.stats
    }
    pub fn enqueue_required(
        self,
        outbox: &mut Outbox,
    ) -> std::result::Result<Enqueued, InvalidLine> {
        outbox.enqueue(self.into_string(), Delivery::Required)
    }
}
struct Build {
    limits: Limits,
    bytes: usize,
    stats: Stats,
}
impl Build {
    fn new(mut limits: Limits, fixed: usize) -> Result<Self> {
        limits.validate()?;
        limits.output_bytes = limits.output_bytes.min(OUT_QUEUE_BYTES - 1);
        if fixed > limits.output_bytes {
            return Err(Error(ErrorKind::OutputLimit));
        }
        Ok(Self {
            limits,
            bytes: fixed,
            stats: Stats::default(),
        })
    }
    fn next(&self) -> Result<Limits> {
        Ok(Limits {
            output_bytes: self
                .limits
                .output_bytes
                .checked_sub(self.bytes)
                .ok_or(Error(ErrorKind::OutputLimit))?,
            work_units: self
                .limits
                .work_units
                .checked_sub(self.stats.work_units)
                .ok_or(Error(ErrorKind::WorkLimit))?,
            ..self.limits
        })
    }
    fn add(&mut self, value: NormalizedJson) -> Result<NormalizedJson> {
        self.bytes = self
            .bytes
            .checked_add(value.as_str().len())
            .ok_or(Error(ErrorKind::OutputLimit))?;
        if self.bytes > self.limits.output_bytes {
            return Err(Error(ErrorKind::OutputLimit));
        }
        let stats = value.stats();
        self.stats.work_units = self
            .stats
            .work_units
            .checked_add(stats.work_units)
            .filter(|&n| n <= self.limits.work_units)
            .ok_or(Error(ErrorKind::WorkLimit))?;
        self.stats.peak_scratch_bytes = self.stats.peak_scratch_bytes.max(stats.peak_scratch_bytes);
        self.stats.containers = self
            .stats
            .containers
            .checked_add(stats.containers)
            .ok_or(Error(ErrorKind::Internal))?;
        self.stats.max_depth = self.stats.max_depth.max(stats.max_depth);
        Ok(value)
    }
    fn id(&mut self, id: &RequestId) -> Result<NormalizedJson> {
        let limits = self.next()?;
        let json = if let Some(text) = id.string() {
            json_values::quote(text, limits)?
        } else {
            json_values::number(id.number().ok_or(Error(ErrorKind::Internal))?, limits)?
        };
        self.add(json)
    }
    fn finish(mut self, parts: &[&str]) -> Result<ReplyLine> {
        let actual = parts
            .iter()
            .try_fold(0usize, |n, p| n.checked_add(p.len()))
            .ok_or(Error(ErrorKind::OutputLimit))?;
        if actual != self.bytes {
            return Err(Error(ErrorKind::Internal));
        }
        self.stats.work_units = self
            .stats
            .work_units
            .checked_add(u64::try_from(actual).map_err(|_| Error(ErrorKind::WorkLimit))?)
            .filter(|&n| n <= self.limits.work_units)
            .ok_or(Error(ErrorKind::WorkLimit))?;
        let mut text = String::new();
        text.try_reserve_exact(actual)
            .map_err(|_| Error(ErrorKind::Allocation))?;
        for part in parts {
            text.push_str(part);
        }
        self.stats.output_bytes = text.len();
        Ok(ReplyLine {
            text: text.into_boxed_str(),
            stats: self.stats,
        })
    }
}
const PREFIX: &str = "{\"type\":\"ext.result\",\"id\":";
pub fn success(id: Option<&RequestId>, result: Option<RawJson<'_>>) -> Result<Option<ReplyLine>> {
    success_with_limits(id, result, Limits::outbound())
}
pub fn success_with_limits(
    id: Option<&RequestId>,
    result: Option<RawJson<'_>>,
    limits: Limits,
) -> Result<Option<ReplyLine>> {
    let Some(id) = id else { return Ok(None) };
    const OK: &str = ",\"ok\":true";
    const RESULT: &str = ",\"result\":";
    let mut build = Build::new(
        limits,
        PREFIX.len() + OK.len() + 1 + if result.is_some() { RESULT.len() } else { 0 },
    )?;
    let id = build.id(id)?;
    let line = if let Some(result) = result {
        let value = json_values::normalize(result, build.next()?)?;
        let value = build.add(value)?;
        build.finish(&[PREFIX, id.as_str(), OK, RESULT, value.as_str(), "}"])?
    } else {
        build.finish(&[PREFIX, id.as_str(), OK, "}"])?
    };
    Ok(Some(line))
}
pub fn failure(
    id: Option<&RequestId>,
    code: &Utf16String,
    message: &Utf16String,
) -> Result<Option<ReplyLine>> {
    failure_with_limits(id, code, message, Limits::outbound())
}
pub fn failure_with_limits(
    id: Option<&RequestId>,
    code: &Utf16String,
    message: &Utf16String,
    limits: Limits,
) -> Result<Option<ReplyLine>> {
    let Some(id) = id else { return Ok(None) };
    const ERROR: &str = ",\"ok\":false,\"error\":{\"code\":";
    const MESSAGE: &str = ",\"message\":";
    let mut build = Build::new(limits, PREFIX.len() + ERROR.len() + MESSAGE.len() + 2)?;
    let id = build.id(id)?;
    let value = json_values::quote(code, build.next()?)?;
    let code = build.add(value)?;
    let value = json_values::quote(message, build.next()?)?;
    let message = build.add(value)?;
    Ok(Some(build.finish(&[
        PREFIX,
        id.as_str(),
        ERROR,
        code.as_str(),
        MESSAGE,
        message.as_str(),
        "}}",
    ])?))
}
pub fn bad_line(error: RequestError) -> Result<ReplyLine> {
    bad_line_with_limits(error, Limits::outbound())
}
pub fn bad_line_with_limits(error: RequestError, limits: Limits) -> Result<ReplyLine> {
    const PREFIX: &str = "{\"type\":\"ext.error\",\"code\":";
    const MESSAGE: &str = ",\"message\":";
    let mut build = Build::new(limits, PREFIX.len() + MESSAGE.len() + 1)?;
    let value = json_values::quote_text(error.code(), build.next()?)?;
    let code = build.add(value)?;
    let value = json_values::quote_text(error.message(), build.next()?)?;
    let message = build.add(value)?;
    build.finish(&[PREFIX, code.as_str(), MESSAGE, message.as_str(), "}"])
}
