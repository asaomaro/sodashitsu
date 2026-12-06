//! One live native source/viewer state; source permit stays owned until drained.
use sodashitsu_protocol::desktop_view::MAX_SAFE;
use std::collections::BTreeSet;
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
