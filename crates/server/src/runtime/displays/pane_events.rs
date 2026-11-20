use super::{Error, Id, Result, Target};
use serde_json::{Value, json};
use sodashitsu_display::{Closed, Name};
use std::{collections::VecDeque, sync::Arc};

pub(super) const MAX_ROWS: usize = 64;
pub(super) const MAX_BYTES: usize = 64 * 1024;

pub(super) struct Row {
    seq: u64,
    target: Target,
    name: Name,
    value: Value,
    bytes: usize,
    policy: Option<Id>,
}

#[derive(Default)]
pub(super) struct Events {
    seq: u64,
    evicted: u64,
    bytes: usize,
    rows: VecDeque<Arc<Row>>,
}

impl Events {
    pub fn cursor(&self) -> u64 {
        self.seq
    }

    pub fn push(
        &mut self,
        target: Target,
        name: Name,
        mut value: Value,
        policy: Option<Id>,
    ) -> Result<()> {
        let seq = self.seq.checked_add(1).ok_or(Error::ObservationLimit)?;
        value["cursor"] = json!(seq);
        let bytes = value.to_string().len();
        if bytes > MAX_BYTES {
            return Err(Error::ObservationLimit);
        }
        let row = Arc::new(Row {
            seq,
            target,
            name,
            value,
            bytes,
            policy,
        });
        while self.rows.len() >= MAX_ROWS || self.bytes + bytes > MAX_BYTES {
            let evicted = self.rows.pop_front().expect("new row fits alone");
            self.evicted = evicted.seq;
            self.bytes -= evicted.bytes;
        }
        self.seq = seq;
        self.rows.push_back(row);
        self.bytes += bytes;
        Ok(())
    }

    pub fn closed(&mut self, item: &Closed) -> Result<()> {
        let metadata = item.metadata();
        self.push(
            metadata.target(),
            metadata.name().clone(),
            json!({
                "type": "display.closed", "pane_id": metadata.target().pane(),
                "id": metadata.target().id(), "version": metadata.target().version(),
                "name": metadata.name(), "reason": item.reason(), "at_ms": item.at_ms()
            }),
            None,
        )
    }

    pub fn revoke_scripts(&mut self) {
        self.rows.retain(|row| {
            if row.policy.is_some() {
                self.bytes -= row.bytes;
                false
            } else {
                true
            }
        });
    }

    pub fn read(
        &self,
        after: u64,
        target: Option<Target>,
        names: &[Name],
    ) -> (Option<Arc<Row>>, u64, u64) {
        let row = self
            .rows
            .iter()
            .find(|row| {
                row.seq > after
                    && target.is_none_or(|target| target == row.target)
                    && (names.is_empty() || names.contains(&row.name))
            })
            .cloned();
        let cursor = row.as_ref().map_or(self.seq, |row| row.seq);
        (row, cursor, self.evicted.saturating_sub(after))
    }
}

impl Row {
    pub fn value(&self) -> &Value {
        &self.value
    }

    pub fn policy(&self) -> Option<Id> {
        self.policy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_oldest_rows_by_count_and_bytes_and_purges_script_rows() {
        let id = || Id::new().unwrap();
        let target = Target::new(id(), id(), id());
        let name = Name::parse("status").unwrap();
        let mut events = Events::default();
        for _ in 0..MAX_ROWS + 5 {
            events
                .push(target, name.clone(), json!({"type": "small"}), None)
                .unwrap();
        }
        let (first, cursor, evicted) = events.read(0, Some(target), &[]);
        assert!(first.is_some());
        assert_eq!((cursor, evicted), (6, 5));
        for _ in 0..4 {
            events
                .push(
                    target,
                    name.clone(),
                    json!({"data": "a".repeat(MAX_BYTES / 3)}),
                    Some(id()),
                )
                .unwrap();
        }
        assert_eq!(events.rows.len(), 2);
        assert!(events.bytes <= MAX_BYTES);
        let newest = events.cursor();
        events.revoke_scripts();
        assert!(events.rows.is_empty());
        assert_eq!(events.bytes, 0);
        assert_eq!(events.cursor(), newest);
        let (_, cursor, dropped) = events.read(newest, None, &[]);
        assert_eq!((cursor, dropped), (newest, 0));
    }
}
