//! Fixed Muse session locator. No latest-file fallback.
use super::{Record, Search, record_metadata_with_limit};
use sodashitsu_persist::{Result, operation::Context};
use sodashitsu_protocol::agent_report::{MuseSessionId, SessionId};
use std::path::Path;

pub(super) fn dates(id: &str) -> Option<Vec<String>> {
    MuseSessionId::parse(id)?;
    let hex = format!("{}{}", &id[..8], &id[9..13]);
    let ms = i64::from_str_radix(&hex, 16).ok()?;
    [0i64, -86_400_000, 86_400_000]
        .into_iter()
        .map(|delta| {
            let date = jiff::Timestamp::from_millisecond(ms.checked_add(delta)?).ok()?;
            Some(date.strftime("%Y/%m/%d").to_string())
        })
        .collect()
}

pub(super) fn visit<T>(
    context: &Context,
    search: &mut Search,
    root: Option<&Path>,
    session: &SessionId,
    maximum: u64,
    mut use_record: impl FnMut(&mut Search, Record<'_, '_>) -> Result<Option<T>>,
) -> Result<Option<T>> {
    let Some(dates) = dates(session.as_str()) else {
        return Ok(None);
    };
    let Some(root) = root else { return Ok(None) };
    let Some(root) = search.root(context, root)? else {
        return Ok(None);
    };
    let mut candidates = Vec::new();
    for date in dates {
        let mut pieces = date.split('/');
        let Some(year) = search.child(context, &root, Path::new(pieces.next().unwrap()))? else {
            continue;
        };
        let Some(month) = search.child(context, &year, Path::new(pieces.next().unwrap()))? else {
            continue;
        };
        let Some(day) = search.child(context, &month, Path::new(pieces.next().unwrap()))? else {
            continue;
        };
        let Some(dir) = search.child(context, &day, Path::new(session.as_str()))? else {
            continue;
        };
        let name = Path::new("session.jsonl");
        let Some(metadata) = record_metadata_with_limit(context, search, &dir, name, maximum)?
        else {
            continue;
        };
        candidates.push((dir, metadata));
    }
    if candidates.len() > 1 {
        search.partial = true;
        return Ok(None);
    }
    let Some((dir, metadata)) = candidates.pop() else {
        return Ok(None);
    };
    let limit = usize::try_from(maximum)
        .unwrap_or(usize::MAX)
        .min(usize::MAX - 1);
    let Some(record) = Record::open_with_limit(
        context,
        search,
        &dir,
        Path::new("session.jsonl"),
        metadata,
        limit,
    )?
    else {
        return Ok(None);
    };
    use_record(search, record)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utc_midnight_uses_timestamp_day_then_neighbors() {
        assert_eq!(
            dates("01991c52-9c00-7000-8000-000000000001").unwrap(),
            vec!["2025/09/06", "2025/09/05", "2025/09/07"]
        );
        assert!(dates("01991c52-9c00-4000-8000-000000000001").is_none());
    }
}
