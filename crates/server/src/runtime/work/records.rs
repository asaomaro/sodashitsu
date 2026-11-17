use super::*;
use std::collections::BTreeMap;
pub(super) struct Record {
    pub id: Id,
    pub owner: Verifier,
    pub binding: InspectionBinding,
    pub kind: Kind,
    pub expires: u64,
    pub expiry: core::Expiry,
    pub catalogue: core::Catalogue,
    pub bytes: usize,
}
pub(super) struct Entry {
    pub record: Arc<Record>,
    pub current: bool,
}
#[derive(Default)]
pub(super) struct Records {
    pub entries: BTreeMap<uuid::Uuid, Entry>,
    pub bytes: usize,
    pub closed: bool,
}
impl Records {
    pub fn current(&self, record: &Arc<Record>) -> bool {
        self.entries
            .get(&record.id.as_uuid())
            .is_some_and(|e| e.current && Arc::ptr_eq(&e.record, record))
    }
    pub fn collect(&mut self, retired: &mut Vec<Arc<Record>>) -> Result<()> {
        let ids: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, e)| !e.current && Arc::strong_count(&e.record) == 1)
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            let e = self.entries.remove(&id).ok_or(Failure::Internal)?;
            self.bytes = self
                .bytes
                .checked_sub(e.record.bytes)
                .ok_or(Failure::Internal)?;
            retired.push(e.record);
        }
        Ok(())
    }
    pub fn next_expiry(&self) -> Option<u64> {
        self.entries
            .values()
            .filter(|e| e.current)
            .map(|e| e.record.expires)
            .min()
    }
    pub fn admit(&mut self, record: Arc<Record>, retired: &mut Vec<Arc<Record>>) -> Result<()> {
        if self.closed {
            return Err(Failure::Cancelled);
        }
        if self.entries.contains_key(&record.id.as_uuid()) {
            return Err(Failure::Internal);
        }
        let owner_count = self
            .entries
            .values()
            .filter(|e| e.record.owner == record.owner)
            .count();
        let mut candidates: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, e)| e.record.owner == record.owner && Arc::strong_count(&e.record) == 1)
            .map(|(id, e)| {
                let same = e.record.binding == record.binding && e.record.kind == record.kind;
                (!same, e.record.expires, *id, e.record.bytes)
            })
            .collect();
        candidates.sort();
        let mut ids = vec![];
        let mut removed_bytes = 0;
        let fits = |n: usize, b: usize| {
            self.entries.len() - n < limits::CATALOGUES
                && owner_count - n < limits::CATALOGUES_PER_SESSION
                && self.bytes - b + record.bytes <= limits::RETAINED_BYTES
        };
        for (different, _, id, bytes) in candidates {
            if different && fits(ids.len(), removed_bytes) {
                break;
            }
            ids.push(id);
            removed_bytes += bytes;
        }
        if !fits(ids.len(), removed_bytes) {
            return Err(Failure::Busy);
        }
        // Plan before any mutation: a failed admission never destroys old caches.
        for entry in self.entries.values_mut() {
            if entry.record.owner == record.owner
                && entry.record.binding == record.binding
                && entry.record.kind == record.kind
            {
                entry.current = false;
            }
        }
        for id in ids {
            let e = self.entries.remove(&id).ok_or(Failure::Internal)?;
            retired.push(e.record);
        }
        self.bytes = self.bytes - removed_bytes + record.bytes;
        self.entries.insert(
            record.id.as_uuid(),
            Entry {
                record,
                current: true,
            },
        );
        Ok(())
    }
}
