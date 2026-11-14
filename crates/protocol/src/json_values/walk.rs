use super::{
    Error, ErrorKind, NormalizedJson, Result,
    budget::{Budget, Storage},
    emit::Output,
    index::{Index, Span, string_end, whitespace},
    number, sort,
};
use crate::raw_json::{RawJson, parse_raw, quote_units};
use std::cmp::Ordering;
const OBJECT: u32 = 1 << 31;
const FIRST: u32 = 1 << 30;
const POSITION: u32 = FIRST - 1;
#[derive(Clone, Copy)]
struct Frame {
    next: u32,
    end: u32,
}
struct Field<'a> {
    key: RawJson<'a>,
    value: Span,
    ordinal: u32,
    index: u32,
}
fn internal() -> Error {
    Error(ErrorKind::Internal)
}
fn raw<'a>(source: &'a str, span: Span, budget: &mut Budget) -> Result<RawJson<'a>> {
    let text = span.text(source)?;
    budget.charge(text.len())?;
    parse_raw(text).map_err(|_| internal())
}
fn key_compare(a: RawJson<'_>, b: RawJson<'_>, budget: &mut Budget) -> Result<Ordering> {
    let mut left = a.units_iter().map_err(|_| internal())?;
    let mut right = b.units_iter().map_err(|_| internal())?;
    loop {
        budget.charge(1)?;
        let left = left.next().transpose().map_err(|_| internal())?;
        let right = right.next().transpose().map_err(|_| internal())?;
        match left.cmp(&right) {
            Ordering::Equal if left.is_some() => {}
            order => return Ok(order),
        }
    }
}
fn array_index(key: RawJson<'_>, budget: &mut Budget) -> Result<u32> {
    let mut index = 0u32;
    let mut count = 0;
    let mut leading_zero = false;
    for unit in key.units_iter().map_err(|_| internal())? {
        budget.charge(1)?;
        let unit = unit.map_err(|_| internal())?;
        if !(48..=57).contains(&unit) || count >= 10 || leading_zero {
            return Ok(u32::MAX);
        }
        let Some(next) = index
            .checked_mul(10)
            .and_then(|n| n.checked_add(u32::from(unit - 48)))
        else {
            return Ok(u32::MAX);
        };
        index = next;
        count += 1;
        leading_zero = count == 1 && unit == 48;
    }
    Ok(if count == 0 || index == u32::MAX {
        u32::MAX
    } else {
        index
    })
}
fn quote(raw: RawJson<'_>, output: &mut Output, budget: &mut Budget) -> Result<()> {
    let mut invalid = false;
    let units = raw
        .units_iter()
        .map_err(|_| internal())?
        .map(|unit| match unit {
            Ok(unit) => unit,
            Err(_) => {
                invalid = true;
                0
            }
        });
    quote_units(units, |part| output.push(part, budget))?;
    if invalid {
        return Err(internal());
    }
    Ok(())
}
fn fields<'a>(
    source: &'a str,
    span: Span,
    index: &Index,
    arena: &mut Storage<Field<'a>>,
    budget: &mut Budget,
) -> Result<u32> {
    let base = arena.len();
    let mut ordinal = 0u32;
    let mut position = whitespace(source, span.start + 1, budget)?;
    while position < span.end - 1 {
        let end = string_end(source, position, budget)?;
        let key = raw(
            source,
            Span {
                start: position,
                end,
            },
            budget,
        )?;
        position = whitespace(source, end, budget)?;
        if source.as_bytes().get(position as usize) != Some(&b':') {
            return Err(internal());
        }
        budget.charge(1)?;
        position = whitespace(source, position + 1, budget)?;
        let value = index.value(source, position, budget)?;
        let index_value = array_index(key, budget)?;
        arena.push(
            Field {
                key,
                value,
                ordinal,
                index: index_value,
            },
            budget,
        )?;
        ordinal = ordinal.checked_add(1).ok_or_else(internal)?;
        position = whitespace(source, value.end, budget)?;
        if source.as_bytes().get(position as usize) == Some(&b',') {
            budget.charge(1)?;
            position = whitespace(source, position + 1, budget)?;
        } else {
            break;
        }
    }
    if position != span.end - 1 {
        return Err(internal());
    }
    let fields = &mut arena.as_mut_slice()[base..];
    sort::sort(fields, budget, |a, b, budget| {
        Ok(key_compare(a.key, b.key, budget)?.then_with(|| a.ordinal.cmp(&b.ordinal)))
    })?;
    let (mut read, mut write) = (0, 0);
    while read < fields.len() {
        let mut end = read + 1;
        let first = fields[read].ordinal;
        while end < fields.len()
            && key_compare(fields[read].key, fields[end].key, budget)? == Ordering::Equal
        {
            end += 1;
        }
        budget.charge(1)?;
        fields.swap(write, end - 1);
        fields[write].ordinal = first;
        write += 1;
        read = end;
    }
    arena.truncate(base + write);
    let fields = &mut arena.as_mut_slice()[base..];
    sort::sort(fields, budget, |a, b, budget| {
        budget.charge(1)?;
        Ok(match (a.index == u32::MAX, b.index == u32::MAX) {
            (false, false) => a.index.cmp(&b.index),
            (false, true) => Ordering::Less,
            (true, false) => Ordering::Greater,
            (true, true) => a.ordinal.cmp(&b.ordinal),
        })
    })?;
    budget.charge(fields.len())?;
    fields.reverse();
    u32::try_from(write).map_err(|_| internal())
}
pub(super) fn walk(root: RawJson<'_>, mut budget: Budget) -> Result<NormalizedJson> {
    let source = root.as_str();
    let index = Index::build(source, &mut budget)?;
    let mut frames: Storage<Frame> = Storage::new();
    let mut arena: Storage<Field<'_>> = Storage::new();
    let mut output = Output::new();
    let mut pending = Some(Span {
        start: 0,
        end: u32::try_from(source.len()).map_err(|_| internal())?,
    });
    loop {
        if let Some(span) = pending.take() {
            budget.charge(1)?;
            match source
                .as_bytes()
                .get(span.start as usize)
                .copied()
                .ok_or_else(internal)?
            {
                b'[' => {
                    output.push("[", &mut budget)?;
                    frames.push(
                        Frame {
                            next: span.start + 1,
                            end: (span.end - 1) | FIRST,
                        },
                        &mut budget,
                    )?;
                }
                b'{' => {
                    let count = fields(source, span, &index, &mut arena, &mut budget)?;
                    output.push("{", &mut budget)?;
                    frames.push(
                        Frame {
                            next: count,
                            end: OBJECT | FIRST,
                        },
                        &mut budget,
                    )?;
                }
                b'"' => quote(raw(source, span, &mut budget)?, &mut output, &mut budget)?,
                b't' => output.push("true", &mut budget)?,
                b'f' => output.push("false", &mut budget)?,
                b'n' => output.push("null", &mut budget)?,
                _ => {
                    let value = number::number_semantic(raw(source, span, &mut budget)?)?;
                    number::emit(value, &mut output, &mut budget)?;
                }
            }
            continue;
        }
        let Some(mut frame) = frames.pop() else { break };
        budget.charge(1)?;
        if frame.end & OBJECT != 0 {
            if frame.next == 0 {
                output.push("}", &mut budget)?;
                continue;
            }
            let field = arena.pop().ok_or_else(internal)?;
            if frame.end & FIRST == 0 {
                output.push(",", &mut budget)?;
            }
            quote(field.key, &mut output, &mut budget)?;
            output.push(":", &mut budget)?;
            frame.next -= 1;
            frame.end &= !FIRST;
            frames.push(frame, &mut budget)?;
            pending = Some(field.value);
        } else {
            frame.next = whitespace(source, frame.next, &mut budget)?;
            let end = frame.end & POSITION;
            if frame.next == end {
                output.push("]", &mut budget)?;
                continue;
            }
            if frame.next > end {
                return Err(internal());
            }
            if frame.end & FIRST == 0 {
                output.push(",", &mut budget)?;
            }
            let value = index.value(source, frame.next, &mut budget)?;
            let mut next = whitespace(source, value.end, &mut budget)?;
            if source.as_bytes().get(next as usize) == Some(&b',') {
                budget.charge(1)?;
                next += 1;
            }
            frame.next = next;
            frame.end &= !FIRST;
            frames.push(frame, &mut budget)?;
            pending = Some(value);
        }
    }
    if arena.len() != 0 {
        return Err(internal());
    }
    arena.discard(&mut budget)?;
    frames.discard(&mut budget)?;
    index.discard(&mut budget)?;
    Ok(output.finish(budget))
}
