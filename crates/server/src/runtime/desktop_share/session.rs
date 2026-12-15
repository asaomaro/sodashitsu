//! One live native source/viewer state; source permit stays owned until drained.
use sodashitsu_protocol::desktop_view::ClipboardOperation;
use sodashitsu_protocol::desktop_view::MAX_SAFE;
use std::{collections::BTreeSet, time::Instant};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Starting,
    Viewing,
    Controlling,
    Closing,
    Drained,
}
pub(super) struct Session {
    phase: Phase,
    allow_input: bool,
    painted: bool,
    last_frame: u64,
    pending_frame: Option<u64>,
    last_input: u64,
    pending_input: BTreeSet<u64>,
    control_request: Option<(u64, bool)>,
    control_seq: u64,
    retired_control: u64,
    clipboard_capable: bool,
    clipboard_granted: bool,
    clipboard_generation: u64,
    clipboard_last_browser: u64,
    clipboard_last_helper: u64,
    clipboard_pending: Option<ClipboardPending>,
    audio_capable: bool,
    audio_enabled: bool,
    audio_generation: u32,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct ClipboardPending {
    pub browser_id: u64,
    pub helper_id: u64,
    pub generation: u64,
    pub operation: ClipboardOperation,
    pub deadline: Instant,
}
impl Session {
    pub fn new() -> Self {
        Self {
            phase: Phase::Starting,
            allow_input: false,
            painted: false,
            last_frame: 0,
            pending_frame: None,
            last_input: 0,
            pending_input: BTreeSet::new(),
            control_request: None,
            control_seq: 0,
            retired_control: 0,
            clipboard_capable: false,
            clipboard_granted: false,
            clipboard_generation: 0,
            clipboard_last_browser: 0,
            clipboard_last_helper: 0,
            clipboard_pending: None,
            audio_capable: false,
            audio_enabled: false,
            audio_generation: 0,
        }
    }
    pub fn ready(
        &mut self,
        policy_allows_input: bool,
        source_allows_input: bool,
    ) -> Result<(), ()> {
        if self.phase != Phase::Starting {
            return Err(());
        }
        self.allow_input = policy_allows_input && source_allows_input;
        self.phase = Phase::Viewing;
        Ok(())
    }
    pub fn clipboard_ready(&mut self, policy: bool, source: bool) -> Result<(), ()> {
        if self.phase != Phase::Viewing || source && !policy {
            return Err(());
        }
        self.clipboard_capable = policy && source;
        Ok(())
    }
    pub fn audio_ready(&mut self, policy: bool, source: bool) -> Result<(), ()> {
        if self.phase != Phase::Viewing || source && !policy {
            return Err(());
        }
        self.audio_capable = policy && source;
        Ok(())
    }
    pub fn audio_capable(&self) -> bool {
        self.audio_capable
    }
    pub fn audio_enabled(&self) -> bool {
        self.audio_enabled
    }
    pub fn audio_generation(&self) -> u32 {
        self.audio_generation
    }
    pub fn audio_control(&mut self, enabled: bool) -> Result<(u32, bool), ()> {
        if !matches!(self.phase, Phase::Viewing | Phase::Controlling) {
            return Err(());
        }
        let generation = self.audio_generation.checked_add(1).ok_or(())?;
        self.audio_generation = generation;
        self.audio_enabled = enabled && self.audio_capable;
        Ok((generation, self.audio_enabled))
    }
    /// Called for every grant message. Off retires pending synchronously.
    pub fn clipboard_grant(&mut self, enabled: bool) -> Result<(u64, bool), ()> {
        if !matches!(self.phase, Phase::Viewing | Phase::Controlling) {
            return Err(());
        }
        let generation = self
            .clipboard_generation
            .checked_add(1)
            .filter(|v| *v <= MAX_SAFE)
            .ok_or(())?;
        self.clipboard_generation = generation;
        self.clipboard_granted = enabled && self.clipboard_capable;
        self.clipboard_pending = None;
        Ok((generation, self.clipboard_granted))
    }
    pub fn clipboard_begin(
        &mut self,
        id: u64,
        operation: ClipboardOperation,
        deadline: Instant,
    ) -> Result<ClipboardPending, ()> {
        if id <= self.clipboard_last_browser
            || id > MAX_SAFE
            || operation == ClipboardOperation::Cancel
        {
            return Err(());
        }
        self.clipboard_last_browser = id;
        if !self.clipboard_granted
            || self.clipboard_pending.is_some()
            || operation == ClipboardOperation::Write && !self.allow_input
            || deadline <= Instant::now()
        {
            return Err(());
        }
        let helper_id = self
            .clipboard_last_helper
            .checked_add(1)
            .filter(|v| *v <= MAX_SAFE)
            .ok_or(())?;
        self.clipboard_last_helper = helper_id;
        let pending = ClipboardPending {
            browser_id: id,
            helper_id,
            generation: self.clipboard_generation,
            operation,
            deadline,
        };
        self.clipboard_pending = Some(pending);
        Ok(pending)
    }
    pub fn clipboard_cancel(&mut self, id: u64) -> bool {
        if self.clipboard_pending.is_some_and(|pending| {
            pending.browser_id == id && pending.generation == self.clipboard_generation
        }) {
            self.clipboard_pending = None;
            true
        } else {
            false
        }
    }
    pub fn clipboard_pending(&self) -> Option<ClipboardPending> {
        self.clipboard_pending
    }
    pub fn clipboard_discard_helper(
        &mut self,
        helper_id: u64,
        generation: u64,
    ) -> Option<ClipboardPending> {
        if self
            .clipboard_pending
            .is_some_and(|p| p.helper_id == helper_id && p.generation == generation)
        {
            self.clipboard_pending.take()
        } else {
            None
        }
    }
    /// Expire only the exact operation observed by the caller. An old timer or
    /// helper result must never retire a later grant or transaction.
    pub fn clipboard_expire(
        &mut self,
        helper_id: u64,
        generation: u64,
        now: Instant,
    ) -> Option<ClipboardPending> {
        let pending = self.clipboard_pending?;
        if pending.helper_id != helper_id
            || pending.generation != generation
            || now < pending.deadline
        {
            return None;
        }
        self.clipboard_pending.take()
    }
    pub fn clipboard_take(&mut self, helper_id: u64, now: Instant) -> Option<ClipboardPending> {
        let pending = self.clipboard_pending?;
        if !self.clipboard_granted
            || pending.generation != self.clipboard_generation
            || pending.helper_id != helper_id
        {
            return None;
        }
        if now >= pending.deadline {
            self.clipboard_pending.take();
            return None;
        }
        self.clipboard_pending.take()
    }
    pub fn frame(&mut self, seq: u64) -> Result<(), ()> {
        if !matches!(self.phase, Phase::Viewing | Phase::Controlling)
            || self.pending_frame.is_some()
            || seq == 0
            || seq > MAX_SAFE
            || self.last_frame.checked_add(1) != Some(seq)
        {
            return Err(());
        }
        self.last_frame = seq;
        self.pending_frame = Some(seq);
        Ok(())
    }
    pub fn ack(&mut self, seq: u64) -> Result<(), ()> {
        if self.pending_frame != Some(seq)
            || !matches!(self.phase, Phase::Viewing | Phase::Controlling)
        {
            return Err(());
        }
        self.pending_frame = None;
        self.painted = true;
        Ok(())
    }
    /// Internal helper control seq is distinct from the browser's input seq.
    pub fn control(&mut self, enabled: bool) -> Result<u64, ()> {
        if self.control_request.is_some()
            || !matches!(self.phase, Phase::Viewing | Phase::Controlling)
            || enabled && (!self.allow_input || !self.painted)
        {
            return Err(());
        }
        let seq = self
            .control_seq
            .checked_add(1)
            .filter(|v| *v <= MAX_SAFE)
            .ok_or(())?;
        self.control_seq = seq;
        self.control_request = Some((seq, enabled));
        Ok(seq)
    }
    /// A release supersedes an unacknowledged enable immediately. Repeated
    /// releases coalesce onto the single outstanding off request.
    pub fn release(&mut self) -> Result<Option<u64>, ()> {
        if !matches!(self.phase, Phase::Viewing | Phase::Controlling) {
            return Err(());
        }
        match self.control_request {
            Some((_, false)) => return Ok(None),
            Some((old, true)) => self.retired_control = self.retired_control.max(old),
            None => {}
        }
        let seq = self
            .control_seq
            .checked_add(1)
            .filter(|v| *v <= MAX_SAFE)
            .ok_or(())?;
        self.control_seq = seq;
        self.control_request = Some((seq, false));
        self.phase = Phase::Viewing;
        Ok(Some(seq))
    }
    /// Obsolete enable acknowledgments cannot restore or publish control.
    pub fn control_ack(&mut self, seq: u64, enabled: bool) -> Result<Option<bool>, ()> {
        if seq > 0 && seq <= self.retired_control {
            return Ok(None);
        }
        if self.control_request != Some((seq, enabled))
            || !matches!(self.phase, Phase::Viewing | Phase::Controlling)
        {
            return Err(());
        }
        self.control_request = None;
        self.phase = if enabled {
            Phase::Controlling
        } else {
            Phase::Viewing
        };
        Ok(Some(enabled))
    }
    pub fn discard_control(&self, seq: u64) -> Result<(), ()> {
        if seq > 0 && seq <= self.retired_control {
            Ok(())
        } else {
            Err(())
        }
    }
    pub fn input(&mut self, seq: u64) -> Result<(), ()> {
        if self.phase != Phase::Controlling
            || !self.painted
            || self.control_request.is_some()
            || seq <= self.last_input
            || seq > MAX_SAFE
            || self.pending_input.len() >= 64
        {
            return Err(());
        }
        self.last_input = seq;
        self.pending_input.insert(seq);
        Ok(())
    }
    pub fn discard_input(&mut self, seq: u64) -> Result<(), ()> {
        if !self.pending_input.remove(&seq) {
            return Err(());
        }
        Ok(())
    }
    pub fn input_ack(&mut self, seq: u64) -> Result<(), ()> {
        if !self.pending_input.remove(&seq) {
            return Err(());
        }
        Ok(())
    }
    pub fn close(&mut self) {
        if self.phase != Phase::Drained {
            self.phase = Phase::Closing;
            self.control_request = None;
            self.clipboard_granted = false;
            self.clipboard_pending = None;
            self.audio_enabled = false;
        }
    }
    /// Caller passes true only after real child wait + stdout/stderr/stdin joins.
    pub fn drained(&mut self, complete: bool) -> Result<(), ()> {
        if self.phase != Phase::Closing || !complete {
            return Err(());
        }
        self.phase = Phase::Drained;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_read_is_independent_of_control_and_old_operations_are_retired() {
        use std::time::Duration;
        let mut s = Session::new();
        s.ready(false, false).unwrap();
        s.clipboard_ready(true, true).unwrap();
        let (generation, enabled) = s.clipboard_grant(true).unwrap();
        assert!(enabled);
        let deadline = Instant::now() + Duration::from_secs(1);
        assert!(
            s.clipboard_begin(1, ClipboardOperation::Write, deadline)
                .is_err()
        );
        let pending = s
            .clipboard_begin(2, ClipboardOperation::Read, deadline)
            .unwrap();
        assert_eq!(pending.generation, generation);
        assert!(s.clipboard_cancel(2));
        assert!(
            s.clipboard_take(pending.helper_id, Instant::now())
                .is_none()
        );
        let newer = s
            .clipboard_begin(3, ClipboardOperation::Read, deadline)
            .unwrap();
        assert!(newer.helper_id > pending.helper_id);
        s.clipboard_grant(false).unwrap();
        s.clipboard_grant(true).unwrap();
        assert!(s.clipboard_take(newer.helper_id, Instant::now()).is_none());
        assert!(
            s.clipboard_begin(3, ClipboardOperation::Read, deadline)
                .is_err()
        );
        let expiring = s
            .clipboard_begin(4, ClipboardOperation::Read, deadline)
            .unwrap();
        assert!(
            s.clipboard_expire(expiring.helper_id, expiring.generation + 1, deadline)
                .is_none()
        );
        assert!(
            s.clipboard_expire(expiring.helper_id, expiring.generation, deadline)
                .is_some()
        );
        let fresh_deadline = Instant::now() + Duration::from_secs(1);
        let next = s
            .clipboard_begin(5, ClipboardOperation::Read, fresh_deadline)
            .unwrap();
        assert!(
            s.clipboard_expire(expiring.helper_id, expiring.generation, deadline)
                .is_none()
        );
        assert!(s.clipboard_take(expiring.helper_id, deadline).is_none());
        assert_eq!(s.clipboard_pending().unwrap().helper_id, next.helper_id);
        assert!(s.clipboard_take(next.helper_id, fresh_deadline).is_none());
        assert!(s.clipboard_pending().is_none());
        assert!(
            s.clipboard_begin(6, ClipboardOperation::Read, fresh_deadline)
                .is_ok()
        );
        s.close();
        assert!(
            s.clipboard_begin(7, ClipboardOperation::Read, fresh_deadline)
                .is_err()
        );
    }
    #[test]
    fn clipboard_result_deadline_has_a_single_decision_boundary() {
        use std::time::Duration;
        for delta in [-1i64, 0, 1] {
            let mut session = Session::new();
            session.ready(true, true).unwrap();
            session.clipboard_ready(true, true).unwrap();
            session.clipboard_grant(true).unwrap();
            let deadline = Instant::now() + Duration::from_secs(1);
            let pending = session
                .clipboard_begin(1, ClipboardOperation::Read, deadline)
                .unwrap();
            let received_at = if delta < 0 {
                deadline - Duration::from_nanos(1)
            } else {
                deadline + Duration::from_nanos(delta as u64)
            };
            let expired =
                session.clipboard_expire(pending.helper_id, pending.generation, received_at);
            let accepted = session.clipboard_take(pending.helper_id, received_at);
            assert_eq!(expired.is_some(), delta >= 0);
            assert_eq!(accepted.is_some(), delta < 0);
            assert!(session.clipboard_pending().is_none());
        }
    }
    #[test]
    fn control_requires_matching_paint_and_source_ack() {
        let mut s = Session::new();
        s.ready(true, true).unwrap();
        assert!(s.control(true).is_err());
        s.frame(1).unwrap();
        assert!(s.ack(2).is_err());
        s.ack(1).unwrap();
        let seq = s.control(true).unwrap();
        assert!(s.input(1).is_err());
        assert!(s.control_ack(seq, false).is_err());
        assert_eq!(s.control_ack(seq, true).unwrap(), Some(true));
        s.input(1).unwrap();
        assert!(s.input(1).is_err());
        s.input_ack(1).unwrap();
        assert!(s.input_ack(1).is_err());
        s.close();
        assert!(s.input(2).is_err());
        assert!(s.drained(false).is_err());
        s.drained(true).unwrap();
    }
    #[test]
    fn release_supersedes_pending_enable_and_coalesces_until_actual_off_ack() {
        let mut s = Session::new();
        s.ready(true, true).unwrap();
        s.frame(1).unwrap();
        s.ack(1).unwrap();
        let on = s.control(true).unwrap();
        let off = s.release().unwrap().unwrap();
        assert!(off > on);
        assert_eq!(s.release().unwrap(), None);
        assert!(s.input(1).is_err());
        assert_eq!(s.control_ack(on, true).unwrap(), None);
        assert_eq!(s.control_ack(on, false).unwrap(), None);
        assert!(s.discard_control(on).is_ok());
        assert!(s.control_ack(off, true).is_err());
        assert_eq!(s.control_ack(off, false).unwrap(), Some(false));
        assert!(s.input(1).is_err());
        assert_eq!(s.control_ack(on, true).unwrap(), None);
        let again = s.control(true).unwrap();
        assert_eq!(s.control_ack(again, true).unwrap(), Some(true));
    }
    #[test]
    fn discarded_input_cannot_be_acknowledged_or_reused() {
        let mut s = Session::new();
        s.ready(true, true).unwrap();
        s.frame(1).unwrap();
        s.ack(1).unwrap();
        let on = s.control(true).unwrap();
        s.control_ack(on, true).unwrap();
        s.input(1).unwrap();
        let off = s.release().unwrap().unwrap();
        s.discard_input(1).unwrap();
        assert!(s.input_ack(1).is_err());
        assert_eq!(s.control_ack(off, false).unwrap(), Some(false));
        let on = s.control(true).unwrap();
        s.control_ack(on, true).unwrap();
        assert!(s.input(1).is_err());
    }
}
