use super::{
    Error, ErrorKind, Result,
    budget::{Budget, Storage},
};
#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    pub start: u32,
    pub end: u32,
}
impl Span {
    pub fn text(self, source: &str) -> Result<&str> {
        source
            .get(self.start as usize..self.end as usize)
            .ok_or(Error(ErrorKind::Internal))
    }
}
fn internal() -> Error {
    Error(ErrorKind::Internal)
}
pub(super) fn whitespace(source: &str, mut position: u32, budget: &mut Budget) -> Result<u32> {
    while source
        .as_bytes()
        .get(position as usize)
        .is_some_and(|c| matches!(c, b' ' | b'\n' | b'\r' | b'\t'))
    {
        budget.charge(1)?;
        position = position.checked_add(1).ok_or_else(internal)?;
    }
    Ok(position)
}
pub(super) fn string_end(source: &str, start: u32, budget: &mut Budget) -> Result<u32> {
    if source.as_bytes().get(start as usize) != Some(&b'"') {
        return Err(internal());
    }
    let mut position = start.checked_add(1).ok_or_else(internal)?;
    budget.charge(1)?;
    loop {
        let byte = *source
            .as_bytes()
            .get(position as usize)
            .ok_or_else(internal)?;
        budget.charge(1)?;
        position = position.checked_add(1).ok_or_else(internal)?;
        if byte == b'"' {
            return Ok(position);
        }
        if byte == b'\\' {
            budget.charge(1)?;
            position = position.checked_add(1).ok_or_else(internal)?;
            if position as usize > source.len() {
                return Err(internal());
            }
        }
    }
}
/// Only indexes already syntax-validated text. It is not a JSON validator.
pub(super) struct Index {
    entries: Storage<Span>,
}
impl Index {
    pub fn build(source: &str, budget: &mut Budget) -> Result<Self> {
        let mut entries: Storage<Span> = Storage::new();
        let mut stack: Storage<u32> = Storage::new();
        let mut position = 0u32;
        while (position as usize) < source.len() {
            let byte = source.as_bytes()[position as usize];
            if byte == b'"' {
                position = string_end(source, position, budget)?;
                continue;
            }
            budget.charge(1)?;
            match byte {
                b'[' | b'{' => {
                    let index = u32::try_from(entries.len()).map_err(|_| internal())?;
                    entries.push(
                        Span {
                            start: position,
                            end: 0,
                        },
                        budget,
                    )?;
                    stack.push(index, budget)?;
                    budget.stats.max_depth = budget.stats.max_depth.max(stack.len());
                }
                b']' | b'}' => {
                    let index = stack.pop().ok_or_else(internal)?;
                    entries
                        .as_mut_slice()
                        .get_mut(index as usize)
                        .ok_or_else(internal)?
                        .end = position.checked_add(1).ok_or_else(internal)?;
                }
                _ => {}
            }
            position = position.checked_add(1).ok_or_else(internal)?;
        }
        if stack.len() != 0 {
            return Err(internal());
        }
        stack.discard(budget)?;
        budget.stats.containers = entries.len();
        Ok(Self { entries })
    }
    pub fn value(&self, source: &str, start: u32, budget: &mut Budget) -> Result<Span> {
        let first = *source.as_bytes().get(start as usize).ok_or_else(internal)?;
        let end = match first {
            b'[' | b'{' => {
                let (mut low, mut high) = (0, self.entries.len());
                let mut found = None;
                while low < high {
                    budget.charge(1)?;
                    let mid = low + (high - low) / 2;
                    let span = self.entries.as_slice()[mid];
                    match span.start.cmp(&start) {
                        std::cmp::Ordering::Less => low = mid + 1,
                        std::cmp::Ordering::Greater => high = mid,
                        std::cmp::Ordering::Equal => {
                            found = Some(span.end);
                            break;
                        }
                    }
                }
                found.ok_or_else(internal)?
            }
            b'"' => string_end(source, start, budget)?,
            _ => {
                let mut end = start;
                while let Some(byte) = source.as_bytes().get(end as usize) {
                    if matches!(byte, b',' | b']' | b'}' | b' ' | b'\n' | b'\r' | b'\t') {
                        break;
                    }
                    budget.charge(1)?;
                    end = end.checked_add(1).ok_or_else(internal)?;
                }
                if end == start {
                    return Err(internal());
                }
                end
            }
        };
        Ok(Span { start, end })
    }
    pub fn discard(self, budget: &mut Budget) -> Result<()> {
        self.entries.discard(budget)
    }
}
