use crate::*;

/// No successful handle can be constructed without the supported OS and process feature.
pub struct Pty {
    _private: (),
}
#[derive(Clone)]
pub struct ExitObserver {
    _private: (),
}
impl Pty {
    pub fn spawn(_spec: SpawnSpec, _limits: Limits) -> Result<Self, StartError> {
        Err(StartError::Unsupported)
    }
    pub fn pid(&self) -> u32 {
        unreachable!("unsupported handle cannot be constructed")
    }
    pub fn try_write(&self, _bytes: &[u8]) -> Result<(), InputError> {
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
impl ExitObserver {
    pub async fn wait(&mut self) -> Result<ExitReport, WaitError> {
        Err(WaitError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_process_capabilities_never_create_a_successful_handle() {
        assert_eq!(
            capabilities(),
            Capabilities {
                linux_pty: false,
                pixel_resize: false,
                fd_adoption: false,
                live_handoff: false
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
