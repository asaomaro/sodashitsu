//! Fixed UTC selection boundaries, with explicit IANA chart bucketing.
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use sodashitsu_protocol::agent_usage_insights::Request;

#[derive(Debug)]
pub enum TimeError {
    Invalid,
    ZoneUnavailable,
    UnknownZone,
}
pub struct Range {
    pub from: i64,
    pub to_exclusive: i64,
    pub previous_from: i64,
    pub zone: TimeZone,
}
impl Range {
    pub fn parse(request: &Request) -> Result<Self, TimeError> {
        let first: Date = request.from.parse().map_err(|_| TimeError::Invalid)?;
        let last: Date = request.to.parse().map_err(|_| TimeError::Invalid)?;
        let utc = |d: Date| {
            d.to_zoned(TimeZone::UTC)
                .map(|z| z.timestamp().as_millisecond())
                .map_err(|_| TimeError::Invalid)
        };
        let from = utc(first)?;
        let to_exclusive = utc(last)?
            .checked_add(86_400_000)
            .ok_or(TimeError::Invalid)?;
        let length = to_exclusive
            .checked_sub(from)
            .filter(|v| *v > 0 && *v <= 366 * 86_400_000)
            .ok_or(TimeError::Invalid)?;
        let previous_from = from.checked_sub(length).ok_or(TimeError::Invalid)?;
        let zone = if request.timezone == "UTC" {
            TimeZone::UTC
        } else if jiff::tz::db().is_definitively_empty() {
            return Err(TimeError::ZoneUnavailable);
        } else {
            jiff::tz::db()
                .get(&request.timezone)
                .map_err(|_| TimeError::UnknownZone)?
        };
        Ok(Self {
            from,
            to_exclusive,
            previous_from,
            zone,
        })
    }
    pub fn bucket(&self, at: i64) -> Result<(String, String), TimeError> {
        let t = Timestamp::from_millisecond(at)
            .map_err(|_| TimeError::Invalid)?
            .to_zoned(self.zone.clone());
        Ok((t.date().to_string(), format!("{:02}", t.hour())))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn valid_utc_dates_and_leap() {
        let value = json!({"from":"2024-02-29","to":"2024-03-01","timezone":"UTC","kind":null,"model":null,"project":null,"account":null,"role":null,"session":null});
        let req = Request::parse(value).unwrap();
        let range = Range::parse(&req).unwrap();
        assert_eq!(range.to_exclusive - range.from, 2 * 86_400_000);
        assert_eq!(
            range.bucket(range.from).unwrap(),
            ("2024-02-29".into(), "00".into())
        );
    }
    #[test]
    fn iana_buckets_keep_the_repeated_dst_hour_and_reject_unknown_zone() {
        let mut value = json!({"from":"2026-11-01","to":"2026-11-01","timezone":"America/New_York","kind":null,"model":null,"project":null,"account":null,"role":null,"session":null});
        let range = Range::parse(&Request::parse(value.clone()).unwrap()).unwrap();
        for stamp in ["2026-11-01T05:30:00Z", "2026-11-01T06:30:00Z"] {
            let at = stamp.parse::<Timestamp>().unwrap().as_millisecond();
            assert_eq!(
                range.bucket(at).unwrap(),
                ("2026-11-01".into(), "01".into())
            );
        }
        value["timezone"] = json!("Invalid/Not_A_Zone");
        assert!(matches!(
            Range::parse(&Request::parse(value).unwrap()),
            Err(TimeError::UnknownZone)
        ));
    }
}
