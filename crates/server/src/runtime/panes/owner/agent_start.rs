//! Owner-side phase publication and tracked writes for a shell launch.
use super::*;
use crate::runtime::panes::hub::agent_start::{Proof, Receipts};
use sodashitsu_protocol::agent_keys::Outcome;

pub(super) struct StartInput {
    pub(super) proof: Arc<Proof>,
    pub(super) sequence: u64,
    pub(super) body: Vec<u8>,
    pub(super) phase: usize,
    pub(super) receipts: Arc<Receipts>,
    pub(super) reply: oneshot::Sender<Result<sodashitsu_pty::PendingInput>>,
}
impl BindingRun {
    pub(in crate::runtime::panes) async fn start_input(
        &self,
        proof: Arc<Proof>,
        sequence: u64,
        body: Vec<u8>,
        phase: usize,
        receipts: Arc<Receipts>,
    ) -> Option<Outcome> {
        let (reply, receive) = oneshot::channel();
        self.control
            .upgrade()?
            .try_send(Control::StartInput(StartInput {
                proof,
                sequence,
                body,
                phase,
                receipts: receipts.clone(),
                reply,
            }))
            .ok()?;
        let pending = match receive.await {
            Ok(Ok(value)) => value,
            _ => return None,
        };
        let expected = pending.expected_bytes();
        let outcome = match pending.wait().await {
            InputWrite::Written(n) if n == expected => Outcome::Written { bytes: n },
            InputWrite::Partial(n) | InputWrite::Written(n) if n > 0 && n < expected => {
                Outcome::Partial { bytes: n }
            }
            InputWrite::Unwritten | InputWrite::Written(0) => Outcome::Unwritten,
            _ => Outcome::Unknown,
        };
        receipts.finish(phase, outcome);
        Some(outcome)
    }
}
impl PromptVerification {
    pub(super) fn start_shell_input(
        &mut self,
        input: StartInput,
        pty: &Pty,
        terminal: &LiveSession,
        responses_empty: bool,
    ) -> bool {
        let StartInput {
            proof,
            sequence,
            body,
            phase,
            receipts,
            reply,
        } = input;
        let gate = Arc::new(InputGate::default());
        let result = (|| {
            if reply.is_closed()
                || proof.current(|| ()).is_none()
                || pty.observation_probe().output_sequence() != Ok(sequence)
            {
                return Err(Error::Conflict);
            }
            if !responses_empty || self.pending.is_some() || pty.pending_write_chunks() != 0 {
                return Err(Error::Busy);
            }
            if !pty.guard_unwritten_output(&gate) {
                return Err(Error::Conflict);
            }
            let evidence = proof.clone();
            if !gate.prepare_with(move || {
                let evidence = evidence.clone();
                async move { evidence.prepare().await }
            }) {
                return Err(Error::Conflict);
            }
            let mut bytes = Vec::new();
            if phase == 0 {
                bytes.extend_from_slice(&body);
            } else {
                bytes.extend_from_slice(b"\x05\x15");
                if terminal.view().bracketed_paste() {
                    bytes.extend_from_slice(PASTE_BEGIN);
                    bytes.extend_from_slice(&body);
                    bytes.extend_from_slice(PASTE_END);
                } else {
                    bytes.extend_from_slice(&body);
                }
                bytes.push(b'\r');
            }
            let _manual = proof
                .run
                .lock_manual_input_generation(proof.generation)
                .ok_or(Error::Conflict)?;
            if pty.observation_probe().output_sequence() != Ok(sequence) {
                return Err(Error::Conflict);
            }
            if proof.current(|| ()).is_none() {
                return Err(Error::Conflict);
            }
            self.active = Some(Arc::downgrade(&gate));
            self.protected_actor = None;
            self.pending_screen = false;
            receipts.possible(phase, bytes.len());
            let callback = proof.clone();
            let result = pty
                .try_write_split_tracked_when(
                    &bytes,
                    b"",
                    Duration::ZERO,
                    proof.deadline,
                    gate.clone(),
                    move |step| callback.current(|| step.perform()).unwrap_or(Ok(None)),
                )
                .map_err(input_error);
            if result.is_err() {
                receipts.rejected(phase);
            }
            result
        })();
        let queued = result.is_ok();
        let _ = reply.send(result);
        queued
    }
}
