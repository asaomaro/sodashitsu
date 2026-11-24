use crate::*;

/// No successful handle can be constructed without the supported OS and process feature.
pub struct Pty {
    _private: (),
}
pub struct PendingInput {
    _private: (),
}
impl PendingInput {
    pub async fn wait(self) -> InputWrite {
        InputWrite::Unknown
    }
}
#[derive(Clone)]
pub struct ExitObserver {
    _private: (),
}
impl Pty {
    pub fn observation_probe(&self) -> ObservationProbe {
        ObservationProbe { _private: () }
    }
    pub fn spawn(_spec: SpawnSpec, _limits: Limits) -> Result<Self, StartError> {
        Err(StartError::Unsupported)
    }
    pub fn pid(&self) -> u32 {
        unreachable!("unsupported handle cannot be constructed")
    }
    pub fn try_write(&self, _bytes: &[u8]) -> Result<(), InputError> {
        Err(InputError::Closed)
    }
    pub fn try_write_revoking(&self, _bytes: &[u8], _gate: &InputGate) -> Result<(), InputError> {
        Err(InputError::Closed)
    }
    pub fn try_write_tracked(
        &self,
        _bytes: &[u8],
        _deadline: std::time::Instant,
    ) -> Result<PendingInput, InputError> {
        Err(InputError::Closed)
    }
    pub fn try_write_tracked_when(
        &self,
        _bytes: &[u8],
        _deadline: std::time::Instant,
        _allowed: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Result<PendingInput, InputError> {
        Err(InputError::Closed)
    }
    pub fn try_write_split_tracked_when(
        &self,
        _first: &[u8],
        _second: &[u8],
        _interval: std::time::Duration,
        _deadline: std::time::Instant,
        _gate: std::sync::Arc<InputGate>,
        _authorize: impl Fn(InputWriteStep<'_>) -> std::io::Result<Option<usize>>
        + Send
        + Sync
        + 'static,
    ) -> Result<PendingInput, InputError> {
        Err(InputError::Closed)
    }
    pub fn pending_write_bytes(&self) -> usize {
        0
    }
    pub fn pending_write_chunks(&self) -> usize {
        0
    }
    pub async fn read(&mut self) -> Option<Vec<u8>> {
        None
    }
    pub fn resize(&self, _geometry: Geometry) -> Result<(), ControlError> {
        Err(ControlError::Closed)
    }
    pub fn geometry(&self) -> Result<Geometry, ControlError> {
        Err(ControlError::Closed)
    }
    pub fn pause(&self) {}
    pub fn resume(&self) {}
    pub fn stop(&self) {}
    pub fn exit_observer(&self) -> ExitObserver {
        ExitObserver { _private: () }
    }
}

#[derive(Clone)]
pub struct ObservationProbe {
    _private: (),
}
pub struct ObservationSample {
    _private: (),
}
#[derive(Clone)]
pub struct ProcessImage {
    _private: (),
}
impl ProcessImage {
    pub fn in_group(&self, _foreground: ForegroundStamp) -> bool {
        false
    }
    pub fn executable_matches(&self) -> bool {
        false
    }
}
pub struct ProcessObservation {
    _private: (),
}
impl ObservationProbe {
    pub fn working_directory(
        &self,
        _deadline: std::time::Instant,
    ) -> Result<std::path::PathBuf, ObservationError> {
        Err(ObservationError::Unsupported)
    }
    pub fn foreground(&self) -> Result<ForegroundStamp, ObservationError> {
        Err(ObservationError::Unsupported)
    }
    pub fn sample(
        &self,
        _deadline: std::time::Instant,
    ) -> Result<ObservationSample, ObservationError> {
        Err(ObservationError::Unsupported)
    }
}
impl ObservationSample {
    pub fn belongs_to(&self, _probe: &ObservationProbe) -> bool {
        false
    }
    pub fn foreground(&self) -> ForegroundStamp {
        unreachable!("unsupported sample cannot be constructed")
    }
    pub fn captured_at(&self) -> std::time::Instant {
        unreachable!("unsupported sample cannot be constructed")
    }
    pub fn processes(&self) -> &[ProcessObservation] {
        &[]
    }
    pub fn into_processes(self) -> Vec<ProcessObservation> {
        Vec::new()
    }
    pub fn same_run_root(&self, _other: &Self) -> bool {
        false
    }
}
impl ProcessObservation {
    pub fn take_input_image(&mut self) -> Option<ProcessImage> {
        None
    }
    pub fn executable_name(&self) -> Option<&str> {
        None
    }
    pub fn argv0_name(&self) -> Option<&str> {
        None
    }
    pub fn command_name(&self) -> Option<&str> {
        None
    }
    pub fn runtime_wrapper(&self) -> Option<crate::RuntimeWrapper> {
        None
    }
    pub fn pid(&self) -> u32 {
        unreachable!("unsupported sample cannot be constructed")
    }
    pub fn parent_pid(&self) -> u32 {
        unreachable!("unsupported sample cannot be constructed")
    }
    pub fn same_process(&self, _other: &Self) -> bool {
        false
    }
}
impl ExitObserver {
    pub async fn wait(&mut self) -> Result<ExitReport, WaitError> {
        Err(WaitError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_observation_never_reports_a_successful_empty_sample() {
        let probe = ObservationProbe { _private: () };
        assert_eq!(probe.foreground(), Err(ObservationError::Unsupported));
        assert!(matches!(
            probe.sample(std::time::Instant::now()),
            Err(ObservationError::Unsupported)
        ));
    }
    #[test]
    fn unavailable_process_capabilities_never_create_a_successful_handle() {
        assert_eq!(
            capabilities(),
            Capabilities {
                linux_pty: false,
                pixel_resize: false,
            }
        );
        let spec = SpawnSpec {
            program: "never-executed".into(),
            args: Vec::new(),
            cwd: "unused".into(),
            env: Default::default(),
            geometry: Geometry::default(),
        };
        assert!(matches!(
            Pty::spawn(spec, Limits::default()),
            Err(StartError::Unsupported)
        ));
    }
}
