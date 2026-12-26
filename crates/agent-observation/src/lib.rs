//! Bounded observations. Screen evidence never grants input or proves model readiness.
#![forbid(unsafe_code)]
mod detect;
pub mod limits;
mod manifests;
mod model;
mod process;
mod screen;
mod tracker;
pub use detect::{
    copilot_fork_composer, detect, detect_display, editable_composer, explicit_approval_choice,
    muse_fork_composer,
};
pub use manifests::DisplayJudgment;
pub use model::{Agent, Evidence, Kind, Reply, Request, State, Status};
pub use screen::Screen;
pub use tracker::ReadinessIdentity;
pub use tracker::{DisplayState, GraphState, Observation, Tracker};

/// Use the same process selection as live observation on an authenticated
/// terminal peer's ancestry. Returns no process for an ambiguous or other agent.
#[cfg(target_os = "linux")]
pub fn reporting_process(
    ancestry: Vec<sodashitsu_pty::ProcessObservation>,
    expected: Kind,
) -> Option<sodashitsu_pty::ProcessObservation> {
    match process::select(ancestry) {
        process::Selection::Selected(kind, process) if kind == expected => Some(process),
        _ => None,
    }
}

/// A validated resume identifier from the unique selected foreground provider.
pub enum ResumeSession {
    Muse(Option<sodashitsu_protocol::agent_report::MuseSessionId>),
    Agy(Option<sodashitsu_protocol::agent_report::AgySessionId>),
    Copilot(Option<sodashitsu_protocol::agent_report::CopilotSessionId>),
    Grok(Option<sodashitsu_protocol::agent_report::GrokSessionId>),
    Cursor(Option<sodashitsu_protocol::agent_report::CursorSessionId>),
}
#[cfg(not(target_os = "linux"))]
pub fn resume_candidate(
    _sample: &sodashitsu_pty::ObservationSample,
    _deadline: std::time::Instant,
) -> Option<
    Option<(
        ResumeSession,
        sodashitsu_pty::ProcessObservation,
        sodashitsu_pty::ProcessImage,
    )>,
> {
    Some(None)
}
#[cfg(target_os = "linux")]
pub fn resume_candidate(
    sample: &sodashitsu_pty::ObservationSample,
    deadline: std::time::Instant,
) -> Option<
    Option<(
        ResumeSession,
        sodashitsu_pty::ProcessObservation,
        sodashitsu_pty::ProcessImage,
    )>,
> {
    let (kind, process) = match process::select(sample.processes().to_vec()) {
        process::Selection::Selected(
            kind @ (Kind::Muse | Kind::Copilot | Kind::Agy | Kind::Grok | Kind::Cursor),
            process,
        ) => (kind, process),
        process::Selection::Selected(_, _) | process::Selection::Unrecognized => return Some(None),
        process::Selection::Ambiguous => return None,
    };
    let session = match kind {
        Kind::Agy => ResumeSession::Agy(
            process
                .agy_resume_id(deadline)
                .ok()?
                .and_then(|id| sodashitsu_protocol::agent_report::AgySessionId::parse(&id)),
        ),
        Kind::Muse => ResumeSession::Muse(
            process
                .muse_resume_id(deadline)
                .ok()?
                .and_then(|id| sodashitsu_protocol::agent_report::MuseSessionId::parse(&id)),
        ),
        Kind::Copilot => ResumeSession::Copilot(
            process
                .copilot_resume_id(deadline)
                .ok()?
                .and_then(|id| sodashitsu_protocol::agent_report::CopilotSessionId::parse(&id)),
        ),
        Kind::Grok => ResumeSession::Grok(
            process
                .grok_resume_id(deadline)
                .ok()?
                .and_then(|id| sodashitsu_protocol::agent_report::GrokSessionId::parse(&id)),
        ),
        Kind::Cursor => ResumeSession::Cursor(
            process
                .cursor_resume_id(deadline)
                .ok()?
                .and_then(|id| sodashitsu_protocol::agent_report::CursorSessionId::parse(&id)),
        ),
        _ => unreachable!(),
    };
    let image = process.pin_image(deadline).ok()?;
    if !image.executable_status().ok()? {
        return None;
    }
    Some(Some((session, process, image)))
}

/// Restricted to Muse SessionStart. The agent must be the foreground job's
/// group leader; nested providers and ambiguous identities are refused.
#[cfg(target_os = "linux")]
pub fn muse_reporter(
    peer: u32,
    deadline: std::time::Instant,
) -> Option<sodashitsu_pty::ProcessObservation> {
    let ancestors =
        sodashitsu_pty::muse_reporter_ancestry(peer, deadline, process::agent_boundary).ok()?;
    let observed = process::nearest_provider(ancestors, Kind::Muse)?;
    (observed.pid() == observed.process_group()).then_some(observed)
}

/// Restricted to Copilot SessionStart from its same-session hook ancestry.
#[cfg(target_os = "linux")]
pub fn copilot_reporter(
    peer: u32,
    deadline: std::time::Instant,
) -> Option<sodashitsu_pty::ProcessObservation> {
    let ancestors =
        sodashitsu_pty::muse_reporter_ancestry(peer, deadline, process::agent_boundary).ok()?;
    let observed = process::nearest_provider(ancestors, Kind::Copilot)?;
    (observed.pid() == observed.process_group()).then_some(observed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
    Unavailable,
    Changed,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid agent observation",
            Self::Limit => "agent observation budget exceeded",
            Self::Unavailable => "agent observation unavailable",
            Self::Changed => "agent observation target changed",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod test_support;

#[cfg(all(test, target_os = "linux"))]
mod muse_process_tests {
    use super::*;
    use std::{
        fs,
        time::{Duration, Instant},
    };

    #[tokio::test]
    async fn muse_ancestry_is_bounded_to_first_provider_and_same_tty() {
        let dir = std::env::temp_dir().join(format!("soda-muse-observe-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let muse = dir.join("muse");
        let claude = dir.join("claude");
        fs::copy("/usr/bin/python3", &muse).unwrap();
        fs::copy("/usr/bin/python3", &claude).unwrap();
        // The parent is the PTY session and group leader; the hook is in a
        // separate group and deliberately has no inherited pane environment.
        let parent = r#"import signal,subprocess,sys,time
def stop(signum,frame): raise SystemExit(0)
signal.signal(signal.SIGTERM,stop)
child = None
try:
 child = subprocess.Popen(['/usr/bin/python3','-c','import time;time.sleep(15)'], env={}, process_group=(-1 if len(sys.argv)>1 and sys.argv[1]=='new-session' else 0), start_new_session=(len(sys.argv)>1 and sys.argv[1]=='new-session'))
 print(child.pid,flush=True)
 time.sleep(15)
finally:
 if child is not None:
  if child.poll() is None: child.kill()
  child.wait()
"#;
        let (mut pty, peer) = crate::test_support::muse_fixture(&muse, parent, vec![]).await;
        let found = muse_reporter(peer, Instant::now() + Duration::from_secs(2)).unwrap();
        assert_eq!(found.pid(), found.process_group());
        let vars = found
            .pane_environment(Instant::now() + Duration::from_secs(2))
            .unwrap();
        assert_eq!(vars.socket, "fixture-socket");
        assert_eq!(vars.pane, "fixture-pane");
        assert_eq!(vars.run, "fixture-run");
        assert_eq!(vars.capability, "fixture-cap");
        crate::test_support::stop_muse_fixture(&mut pty).await;
        let (mut pty, peer) = crate::test_support::muse_fixture(&claude, parent, vec![]).await;
        assert!(muse_reporter(peer, Instant::now() + Duration::from_secs(2)).is_none());
        crate::test_support::stop_muse_fixture(&mut pty).await;
        let (mut pty, peer) =
            crate::test_support::muse_fixture(&muse, parent, vec!["new-session".into()]).await;
        assert!(muse_reporter(peer, Instant::now() + Duration::from_secs(2)).is_none());
        crate::test_support::stop_muse_fixture(&mut pty).await;
        // The inner Muse shares the root job group and is not its leader.
        let outer = r#"import signal,subprocess,sys,time
def stop(signum,frame): raise SystemExit(0)
signal.signal(signal.SIGTERM,stop)
child = None
try:
 child=subprocess.Popen([sys.argv[1],'-c',sys.argv[2]],env={})
 child.wait()
finally:
 if child is not None:
  try: child.wait(timeout=0.1)
  except subprocess.TimeoutExpired:
   child.kill()
   child.wait()
"#;
        let (mut pty, peer) = crate::test_support::muse_fixture(
            std::path::Path::new("/usr/bin/python3"),
            outer,
            vec![muse.into_os_string(), parent.into()],
        )
        .await;
        assert!(muse_reporter(peer, Instant::now() + Duration::from_secs(2)).is_none());
        crate::test_support::stop_muse_fixture(&mut pty).await;
        fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(all(test, target_os = "linux"))]
mod copilot_reporter_tests {
    use super::*;
    use std::{
        fs,
        time::{Duration, Instant},
    };
    #[tokio::test]
    async fn separate_group_same_terminal_and_other_provider() {
        let dir =
            std::env::temp_dir().join(format!("soda-copilot-observe-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let copilot = dir.join("copilot");
        let claude = dir.join("claude");
        fs::copy("/usr/bin/python3", &copilot).unwrap();
        fs::copy("/usr/bin/python3", &claude).unwrap();
        let script = r#"import signal,subprocess,time
def stop(signum,frame): raise SystemExit(0)
signal.signal(signal.SIGTERM,stop)
c=subprocess.Popen(['/usr/bin/python3','-c','import time;time.sleep(15)'],process_group=0)
print(c.pid,flush=True)
try: time.sleep(15)
finally: c.kill(); c.wait()
"#;
        let (mut pty, peer) = crate::test_support::muse_fixture(&copilot, script, vec![]).await;
        assert!(copilot_reporter(peer, Instant::now() + Duration::from_secs(2)).is_some());
        crate::test_support::stop_muse_fixture(&mut pty).await;
        let (mut pty, peer) = crate::test_support::muse_fixture(&claude, script, vec![]).await;
        assert!(copilot_reporter(peer, Instant::now() + Duration::from_secs(2)).is_none());
        crate::test_support::stop_muse_fixture(&mut pty).await;
        fs::remove_dir_all(dir).unwrap();
    }
}
