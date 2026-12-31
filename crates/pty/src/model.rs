use std::{collections::BTreeMap, ffi::OsString, io, path::PathBuf, time::Duration};

/// Fixed observation failures. Neither OS error text nor process arguments escape here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObservationError {
    Closed,
    Unavailable,
    Changed,
    Limit,
    Deadline,
    Unsupported,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForegroundStamp(pub(crate) u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeWrapper {
    Claude,
    Codex,
    Copilot,
    Opencode,
    Bob,
    Cursor,
    Pi,
    Gemini,
    Cline,
    Kimi,
    Hermes,
    Qwen,
    Letta,
    Omp,
    Mastracode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub cols: u16,
    pub rows: u16,
    pub pixel_width: u16,
    pub pixel_height: u16,
}
impl Default for Geometry {
    fn default() -> Self {
        Self {
            cols: 132,
            rows: 43,
            pixel_width: 0,
            pixel_height: 0,
        }
    }
}
impl Geometry {
    pub fn validate(self) -> Result<(), StartError> {
        if (1..=4096).contains(&self.cols) && (1..=4096).contains(&self.rows) {
            Ok(())
        } else {
            Err(StartError::InvalidGeometry)
        }
    }
}

#[derive(Debug, Clone)]
pub struct SpawnSpec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: BTreeMap<OsString, OsString>,
    pub geometry: Geometry,
}
impl SpawnSpec {
    pub fn validate(&self) -> Result<(), StartError> {
        let nul = |s: &std::ffi::OsStr| s.as_encoded_bytes().contains(&0);
        if !self.program.is_absolute()
            || !self.cwd.is_absolute()
            || nul(self.program.as_os_str())
            || nul(self.cwd.as_os_str())
            || self.args.iter().any(|s| nul(s))
            || self.env.iter().any(|(k, v)| {
                k.is_empty() || nul(k) || nul(v) || k.as_encoded_bytes().contains(&b'=')
            })
        {
            return Err(StartError::InvalidSpec);
        }
        self.geometry.validate()
    }
}

/// Internal queue limits. Payload already returned to callers is owned by those callers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub chunk_bytes: usize,
    /// Optional capacity for a tracked packet with both parts present.
    pub tracked_split_bytes: Option<usize>,
    pub input_chunks: usize,
    pub output_chunks: usize,
    pub grace: Duration,
    pub shutdown_timeout: Duration,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            chunk_bytes: 8192,
            tracked_split_bytes: None,
            input_chunks: 32,
            output_chunks: 32,
            grace: Duration::from_millis(200),
            shutdown_timeout: Duration::from_secs(3),
        }
    }
}
impl Limits {
    pub fn validate(self) -> Result<(), StartError> {
        if !(1..=65536).contains(&self.chunk_bytes)
            || self
                .tracked_split_bytes
                .is_some_and(|bytes| !(1..=65536).contains(&bytes))
            || !(1..=64).contains(&self.input_chunks)
            || !(1..=64).contains(&self.output_chunks)
            || self.grace > Duration::from_secs(2)
            || !(Duration::from_millis(100)..=Duration::from_secs(5))
                .contains(&self.shutdown_timeout)
            || self.grace >= self.shutdown_timeout
        {
            Err(StartError::InvalidLimits)
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    pub linux_pty: bool,
    pub pixel_resize: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Exited,
    StopRequested,
    OutputClosed,
    ReadIo,
    WriteIo,
    OwnershipLost,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitReport {
    pub cause: Cause,
    pub code: Option<i32>,
    pub signal: Option<i32>,
    pub leader_reaped: bool,
    pub io_drained: bool,
    pub group_signal_error: bool,
    pub timed_out: bool,
}

#[derive(Debug)]
pub enum StartError {
    Unsupported,
    NoRuntime,
    InvalidSpec,
    InvalidGeometry,
    InvalidLimits,
    DirectoryChanged,
    PreflightRejected,
    Io(io::Error),
}
impl From<io::Error> for StartError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for StartError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

/// What the kernel accepted for one tracked input packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputWrite {
    Written(usize),
    Partial(usize),
    Unwritten,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputError {
    Closed,
    TooLarge,
    Full,
}
impl std::fmt::Display for InputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for InputError {}

#[derive(Debug)]
pub enum ControlError {
    Closed,
    InvalidGeometry,
    Io(io::Error),
}
impl std::fmt::Display for ControlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ControlError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitError {
    Unsupported,
    SupervisorGone,
}
impl std::fmt::Display for WaitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for WaitError {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn geometry_limits_and_pixels_have_explicit_bounds() {
        for size in [0, 4097, u16::MAX] {
            assert!(matches!(
                Geometry {
                    cols: size,
                    ..Geometry::default()
                }
                .validate(),
                Err(StartError::InvalidGeometry)
            ));
            assert!(matches!(
                Geometry {
                    rows: size,
                    ..Geometry::default()
                }
                .validate(),
                Err(StartError::InvalidGeometry)
            ));
        }
        Geometry {
            cols: 1,
            rows: 4096,
            pixel_width: u16::MAX,
            pixel_height: 0,
        }
        .validate()
        .unwrap();
    }
    #[test]
    fn queue_and_shutdown_limits_reject_unbounded_or_incoherent_values() {
        Limits::default().validate().unwrap();
        for l in [
            Limits {
                chunk_bytes: 0,
                ..Limits::default()
            },
            Limits {
                chunk_bytes: 65537,
                ..Limits::default()
            },
            Limits {
                tracked_split_bytes: Some(0),
                ..Limits::default()
            },
            Limits {
                tracked_split_bytes: Some(65_537),
                ..Limits::default()
            },
            Limits {
                input_chunks: 0,
                ..Limits::default()
            },
            Limits {
                output_chunks: 65,
                ..Limits::default()
            },
            Limits {
                grace: Duration::from_secs(3),
                ..Limits::default()
            },
            Limits {
                shutdown_timeout: Duration::from_millis(10),
                ..Limits::default()
            },
            Limits {
                shutdown_timeout: Duration::from_secs(6),
                ..Limits::default()
            },
            Limits {
                shutdown_timeout: Duration::from_millis(200),
                ..Limits::default()
            },
        ] {
            assert!(
                matches!(l.validate(), Err(StartError::InvalidLimits)),
                "{l:?}"
            );
        }
    }
    #[cfg(unix)]
    #[test]
    fn spawn_spec_rejects_shell_lookup_and_invalid_os_values_without_lossy_utf8() {
        use std::os::unix::ffi::OsStringExt;
        let good = SpawnSpec {
            program: "/bin/sh".into(),
            args: vec![OsString::from_vec(vec![0xff])],
            cwd: "/tmp".into(),
            env: BTreeMap::new(),
            geometry: Geometry::default(),
        };
        good.validate().unwrap();
        for bad in [
            SpawnSpec {
                program: "sh".into(),
                ..good.clone()
            },
            SpawnSpec {
                cwd: "relative".into(),
                ..good.clone()
            },
            SpawnSpec {
                args: vec!["a\0b".into()],
                ..good.clone()
            },
            SpawnSpec {
                env: [("A=B".into(), "value".into())].into(),
                ..good.clone()
            },
            SpawnSpec {
                env: [("".into(), "value".into())].into(),
                ..good.clone()
            },
            SpawnSpec {
                env: [("A".into(), "a\0b".into())].into(),
                ..good.clone()
            },
        ] {
            assert!(matches!(bad.validate(), Err(StartError::InvalidSpec)));
        }
    }
}
