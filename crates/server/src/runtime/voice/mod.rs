//! Own the unchanged Python VOICEVOX supervisor and its inference process.
mod player;
#[cfg(test)]
mod tests;
mod wire;

pub use player::{PlaybackError, play_wav, validate_device};

use super::child_group::{ChildGroup, wait_for_group};
use serde::Serialize;
use std::{
    fmt, io,
    path::PathBuf,
    process::{Command, ExitStatus, Stdio},
    time::Duration,
};
use tokio::{
    io::{AsyncWriteExt, BufReader},
    process::{ChildStdin, ChildStdout},
    runtime::Handle,
    task::JoinHandle,
    time::{Instant, sleep, timeout, timeout_at},
};

const START_TIME: Duration = Duration::from_secs(60);
const SYNTHESIS_TIME: Duration = Duration::from_secs(120);
const SPEAKERS_TIME: Duration = Duration::from_secs(10);
const SHUTDOWN_TIME: Duration = Duration::from_secs(3);
const LEASE_TIME: Duration = Duration::from_secs(1);
const REAP_TIME: Duration = Duration::from_secs(3);
const TEXT_BYTES: usize = 64 * 1024;
const PATH_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidConfig,
    InvalidRequest,
    Launch,
    Unready,
    Closed,
    InvalidResponse,
    OutputLimit,
    Rejected,
    Cancelled,
    Timeout,
    Shutdown,
    Reap,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidConfig => "invalid Python voice worker configuration",
            Self::InvalidRequest => "invalid voice synthesis request",
            Self::Launch => "could not start the Python voice worker",
            Self::Unready => "Python voice worker did not start the selected CPU CORE",
            Self::Closed => "Python voice worker connection closed",
            Self::InvalidResponse => "invalid response from the Python voice worker",
            Self::OutputLimit => "Python voice worker response exceeded the size limit",
            Self::Rejected => "Python voice worker rejected synthesis",
            Self::Cancelled => "Python voice worker operation was cancelled",
            Self::Timeout => "Python voice worker timed out",
            Self::Shutdown => "Python voice worker did not shut down cleanly",
            Self::Reap => "Python voice worker cleanup did not finish",
        })
    }
}

impl std::error::Error for Error {}

pub struct Profile {
    pub python: PathBuf,
    pub python_path: Option<PathBuf>,
    pub assets_dir: PathBuf,
    pub runtime_dir: PathBuf,
    pub data_dir: PathBuf,
    pub version: String,
}

impl Profile {
    fn validate(&self) -> Result<(), Error> {
        let paths = [
            &self.python,
            &self.assets_dir,
            &self.runtime_dir,
            &self.data_dir,
        ];
        if paths
            .into_iter()
            .chain(self.python_path.iter())
            .any(|path| {
                !path.is_absolute() || path.to_str().is_none_or(|path| path.len() > PATH_BYTES)
            })
            || self.version.is_empty()
            || self.version.len() > 64
            || !self
                .version
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b".-".contains(&byte))
        {
            return Err(Error::InvalidConfig);
        }
        Ok(())
    }
}

pub fn validate_text(speaker: u32, text: &str) -> Result<(), Error> {
    if speaker > i32::MAX as u32 || text.trim().is_empty() || text.len() > TEXT_BYTES {
        return Err(Error::InvalidRequest);
    }
    Ok(())
}

pub struct Worker {
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    group: Option<ChildGroup>,
    reap: Option<JoinHandle<io::Result<ExitStatus>>>,
    pid: u32,
    idle: bool,
}

impl Worker {
    pub async fn start(profile: &Profile) -> Result<Self, Error> {
        Self::start_cancellable(profile, std::future::pending()).await
    }

    pub async fn start_cancellable(
        profile: &Profile,
        cancel: impl Future<Output = ()>,
    ) -> Result<Self, Error> {
        profile.validate()?;
        let mut command = Command::new(&profile.python);
        command
            .args(["-B", "-u"])
            .arg(profile.assets_dir.join("resident.py"))
            .env_clear()
            .env("PYTHONUTF8", "1")
            .env("PYTHONNOUSERSITE", "1")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            for key in ["SystemRoot", "windir", "PATH", "TEMP", "TMP"] {
                if let Some(val) = std::env::var_os(key) {
                    command.env(key, val);
                }
            }
            command.creation_flags(0x0800_0000);
        }
        if let Some(path) = &profile.python_path {
            command.env("PYTHONPATH", path);
        }
        let mut child = command.spawn().map_err(|_| Error::Launch)?;
        let pid = child.id();
        let input = child.stdin.take();
        let mut group = ChildGroup::new(child);
        let input = ChildStdin::from_std(input.ok_or(Error::Launch)?).map_err(|_| Error::Launch)?;
        let output = ChildStdout::from_std(group.take_stdout().ok_or(Error::Launch)?)
            .map_err(|_| Error::Launch)?;
        let mut worker = Self {
            input: Some(input),
            output: BufReader::new(output),
            group: Some(group),
            reap: None,
            pid,
            idle: false,
        };
        let deadline = Instant::now() + START_TIME;
        let initialize = async {
            worker
                .write(&Start {
                    runtime_dir: &profile.runtime_dir,
                    data_dir: &profile.data_dir,
                    threads: 2,
                    acceleration_mode: "CPU",
                    version: &profile.version,
                })
                .await?;
            let line = wire::read_line(&mut worker.output, wire::READY_BYTES).await?;
            wire::ready(&line, &profile.version)
        };
        let ready = tokio::select! {
            biased;
            _ = cancel => Err(Error::Cancelled),
            result = timeout_at(deadline, initialize) => result.unwrap_or(Err(Error::Timeout)),
        };
        if let Err(error) = ready {
            worker.abort().await?;
            return Err(error);
        }
        if Instant::now() >= deadline {
            worker.abort().await?;
            return Err(Error::Timeout);
        }
        worker.idle = true;
        Ok(worker)
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub async fn synthesize(&mut self, speaker: u32, text: &str) -> Result<Vec<u8>, Error> {
        validate_text(speaker, text)?;
        self.synthesize_until(speaker, text, Instant::now() + SYNTHESIS_TIME)
            .await
    }

    pub async fn speakers(
        &mut self,
    ) -> Result<Vec<sodashitsu_protocol::voice_speakers::Speaker>, Error> {
        if !self.idle || self.group.is_none() {
            return Err(Error::Closed);
        }
        let id = sodashitsu_domain::new_id().map_err(|_| Error::InvalidRequest)?;
        self.idle = false;
        let mut lifetime = ActiveRequest {
            worker: self,
            runtime: Handle::current(),
            armed: true,
        };
        let deadline = Instant::now() + SPEAKERS_TIME;
        let result = timeout_at(deadline, async {
            lifetime
                .worker
                .write(&SpeakersRequest {
                    id,
                    request: SpeakersOperation {
                        operation: "speakers",
                    },
                })
                .await?;
            let line = wire::read_line(
                &mut lifetime.worker.output,
                sodashitsu_protocol::voice_speakers::MAX_BYTES,
            )
            .await?;
            let rows = wire::speakers(&line, id)?;
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            Ok(rows)
        })
        .await
        .unwrap_or(Err(Error::Timeout));
        lifetime.armed = false;
        drop(lifetime);
        match result {
            Ok(rows) => {
                self.idle = true;
                Ok(rows)
            }
            Err(error) => {
                self.close_lease().await?;
                Err(error)
            }
        }
    }

    async fn synthesize_until(
        &mut self,
        speaker: u32,
        text: &str,
        deadline: Instant,
    ) -> Result<Vec<u8>, Error> {
        if !self.idle || self.group.is_none() {
            return Err(Error::Closed);
        }
        let id = sodashitsu_domain::new_id().map_err(|_| Error::InvalidRequest)?;
        self.idle = false;
        let mut request_lifetime = ActiveRequest {
            worker: self,
            runtime: Handle::current(),
            armed: true,
        };
        let result = timeout_at(deadline, async {
            request_lifetime
                .worker
                .write(&Request {
                    id,
                    request: Synthesis {
                        operation: "synthesize",
                        speaker,
                        text,
                    },
                })
                .await?;
            let line =
                wire::read_line(&mut request_lifetime.worker.output, wire::REPLY_BYTES).await?;
            let wav = wire::wav(&line, id)?;
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            Ok(wav)
        })
        .await
        .unwrap_or(Err(Error::Timeout));
        request_lifetime.armed = false;
        drop(request_lifetime);
        match result {
            Ok(wav) => {
                self.idle = true;
                Ok(wav)
            }
            Err(error) => {
                self.close_lease().await?;
                Err(error)
            }
        }
    }

    pub async fn shutdown(mut self) -> Result<(), Error> {
        if !self.idle {
            self.close_lease().await?;
            return Err(Error::Shutdown);
        }
        let deadline = Instant::now() + SHUTDOWN_TIME;
        let sent = timeout_at(deadline, self.write(&Shutdown { shutdown: true })).await;
        let status = self.finish(deadline).await?;
        if matches!(sent, Ok(Ok(()))) && status.success() {
            Ok(())
        } else {
            Err(Error::Shutdown)
        }
    }

    pub async fn abort(mut self) -> Result<(), Error> {
        self.close_lease().await
    }

    async fn write(&mut self, frame: &impl Serialize) -> Result<(), Error> {
        let mut bytes = serde_json::to_vec(frame).map_err(|_| Error::InvalidRequest)?;
        bytes.push(b'\n');
        self.input
            .as_mut()
            .ok_or(Error::Closed)?
            .write_all(&bytes)
            .await
            .map_err(|_| Error::Closed)
    }

    async fn close_lease(&mut self) -> Result<(), Error> {
        self.begin_lease_cleanup(&Handle::current());
        if self.reap.is_some() {
            self.wait_for_reaper(LEASE_TIME + REAP_TIME).await?;
        }
        Ok(())
    }

    fn begin_lease_cleanup(&mut self, runtime: &Handle) {
        self.idle = false;
        drop(self.input.take());
        if let Some(mut group) = self.group.take() {
            self.reap = Some(runtime.spawn_blocking(move || {
                let deadline = std::time::Instant::now() + LEASE_TIME;
                while std::time::Instant::now() < deadline && matches!(group.exited(), Ok(false)) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                group.finish_after_group(wait_for_group)
            }));
        }
    }

    async fn finish(&mut self, deadline: Instant) -> Result<ExitStatus, Error> {
        if self.reap.is_none() {
            let group = self.group.as_mut().ok_or(Error::Closed)?;
            while Instant::now() < deadline && matches!(group.exited(), Ok(false)) {
                sleep(Duration::from_millis(10)).await;
            }
            drop(self.input.take());
            let mut group = self
                .group
                .take()
                .expect("worker still owns its process group");
            self.reap = Some(tokio::task::spawn_blocking(move || {
                group.finish_after_group(wait_for_group)
            }));
        }
        self.wait_for_reaper(REAP_TIME).await
    }

    async fn wait_for_reaper(&mut self, maximum: Duration) -> Result<ExitStatus, Error> {
        // A cancelled caller can still join this reaper through abort().
        let reap = self.reap.as_mut().expect("worker created a reaper");
        let result = timeout(maximum, reap).await.map_err(|_| Error::Reap)?;
        self.reap.take();
        result.map_err(|_| Error::Reap)?.map_err(|_| Error::Reap)
    }
}

struct ActiveRequest<'a> {
    worker: &'a mut Worker,
    runtime: Handle,
    armed: bool,
}

impl Drop for ActiveRequest<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.worker.begin_lease_cleanup(&self.runtime);
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        drop(self.input.take());
        if let Some(mut group) = self.group.take() {
            let cleanup = move || {
                let _ = group.finish_after_group(wait_for_group);
            };
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                drop(runtime.spawn_blocking(cleanup));
            } else {
                drop(std::thread::spawn(cleanup));
            }
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Start<'a> {
    runtime_dir: &'a std::path::Path,
    data_dir: &'a std::path::Path,
    threads: u8,
    acceleration_mode: &'static str,
    version: &'a str,
}

#[derive(Serialize)]
struct Request<'a> {
    id: uuid::Uuid,
    request: Synthesis<'a>,
}

#[derive(Serialize)]
struct SpeakersRequest {
    id: uuid::Uuid,
    request: SpeakersOperation,
}
#[derive(Serialize)]
struct SpeakersOperation {
    operation: &'static str,
}

#[derive(Serialize)]
struct Synthesis<'a> {
    operation: &'static str,
    speaker: u32,
    text: &'a str,
}

#[derive(Serialize)]
struct Shutdown {
    shutdown: bool,
}
