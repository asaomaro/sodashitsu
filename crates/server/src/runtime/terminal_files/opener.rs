//! One owned reaper for every accepted external-open attempt.
mod program_search;
use super::*;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::AtomicUsize,
};
use tokio::sync::{oneshot, watch};

const OBSERVE: Duration = Duration::from_secs(2);
type State = (&'static str, Option<&'static str>);
pub(super) struct Progress {
    sender: watch::Sender<State>,
}
impl Progress {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            sender: watch::channel(("accepted", None)).0,
        })
    }
    pub fn current(&self) -> State {
        *self.sender.borrow()
    }
    fn finish(&self, state: State) {
        self.sender.send_if_modified(|current| {
            if current.0 == "accepted" {
                *current = state;
                true
            } else {
                false
            }
        });
    }
}
struct ObservationGuard(Arc<Progress>);
impl Drop for ObservationGuard {
    fn drop(&mut self) {
        if self.0.current().0 == "accepted" {
            self.0.finish(("unknown", None));
        }
    }
}
pub(super) struct Opener {
    slots: Arc<AtomicUsize>,
    stopped: AtomicBool,
    program: Arc<Mutex<Option<Option<PathBuf>>>>,
    #[cfg(test)]
    fixture: Mutex<Option<PathBuf>>,
    #[cfg(test)]
    before: Mutex<Option<TestPause>>,
    #[cfg(test)]
    after: Mutex<Option<TestPause>>,
}
#[cfg(test)]
struct TestPause {
    entered: std::sync::mpsc::Sender<()>,
    release: std::sync::mpsc::Receiver<()>,
}
#[cfg(test)]
impl TestPause {
    fn wait(self) {
        let _ = self.entered.send(());
        let _ = self.release.recv();
    }
}
struct Permit(Arc<AtomicUsize>);
impl Drop for Permit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}
impl Opener {
    pub fn new() -> Self {
        let program = Arc::new(Mutex::new(None));
        let output = program.clone();
        let path = std::env::var_os("PATH");
        #[cfg(target_os = "macos")]
        let desktop = true;
        #[cfg(not(target_os = "macos"))]
        let desktop = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty())
            || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        let cwd = std::env::current_dir().ok();
        let _ = std::thread::Builder::new()
            .name("soda-find-opener".into())
            .spawn(move || {
                let result = program_search::search(
                    desktop,
                    path,
                    cwd,
                    Instant::now() + Duration::from_secs(5),
                );
                if let Some(result) = result {
                    if let Ok(mut state) = output.lock() {
                        *state = Some(result);
                    }
                }
            });
        Self {
            slots: Arc::new(AtomicUsize::new(0)),
            stopped: AtomicBool::new(false),
            program,
            #[cfg(test)]
            fixture: Mutex::new(None),
            #[cfg(test)]
            before: Mutex::new(None),
            #[cfg(test)]
            after: Mutex::new(None),
        }
    }
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }
    fn permit(&self) -> Result<Permit, &'static str> {
        if self.stopped.load(Ordering::Acquire) {
            return Err("unavailable");
        }
        self.slots
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < 4).then_some(n + 1)
            })
            .map_err(|_| "busy")?;
        let permit = Permit(self.slots.clone());
        if self.stopped.load(Ordering::Acquire) {
            return Err("unavailable");
        }
        Ok(permit)
    }
    fn program(&self) -> Result<Option<PathBuf>, &'static str> {
        if self.stopped.load(Ordering::Acquire) {
            return Err("unavailable");
        }
        #[cfg(test)]
        if let Some(path) = self.fixture.lock().map_err(|_| "unavailable")?.clone() {
            return Ok(Some(path));
        }
        self.program
            .lock()
            .map_err(|_| "unavailable")?
            .clone()
            .ok_or("unavailable")
    }
}
fn refused(file: &Resolved) -> bool {
    fn suffix(path: &Path) -> bool {
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            return false;
        };
        #[cfg(windows)]
        const BLOCKED: &[&str] = &[
            "exe", "bat", "cmd", "com", "ps1", "psm1", "psd1", "vbs", "vbe", "js", "jse", "wsf",
            "wsh", "msi", "msp", "mst", "scr", "lnk", "pif", "hta", "cpl", "msc", "reg", "inf",
            "jar", "application", "appref-ms", "gadget", "vb", "ws", "scf", "shs", "url", "chm",
            "py", "pyw", "appinstaller", "msix", "appx", "settingcontent-ms", "library-ms",
            "website", "diagcab", "wsc", "sct",
        ];
        #[cfg(target_os = "macos")]
        const BLOCKED: &[&str] = &[
            "app", "command", "pkg", "mpkg", "dmg", "scpt", "scptd", "applescript", "workflow",
            "action", "osax", "tool", "jar", "terminal", "webloc", "inetloc",
        ];
        #[cfg(all(unix, not(target_os = "macos")))]
        const BLOCKED: &[&str] = &["desktop", "appimage", "run", "jar"];
        if BLOCKED.iter().any(|v| ext.eq_ignore_ascii_case(v)) {
            return true;
        }
        #[cfg(windows)]
        if let Ok(pathext) = std::env::var("PATHEXT") {
            let dot_ext = format!(".{ext}");
            if pathext
                .split(';')
                .any(|e| !e.is_empty() && e.trim().eq_ignore_ascii_case(&dot_ext))
            {
                return true;
            }
        }
        false
    }
    (file.file && file.mode & 0o111 != 0) || suffix(&file.logical) || suffix(&file.canonical)
}
fn finish_wait(
    progress: &Progress,
    deadline: Instant,
    observed: Instant,
    status: std::io::Result<std::process::ExitStatus>,
) {
    if observed >= deadline {
        progress.finish(("handed_off", None));
    } else {
        match status {
            #[cfg(windows)]
            Ok(status) if status.success() || status.code() == Some(1) => {
                progress.finish(("handed_off", None))
            }
            #[cfg(not(windows))]
            Ok(status) if status.success() => progress.finish(("handed_off", None)),
            Ok(_) => progress.finish(("failed", Some("open_failed"))),
            Err(_) => progress.finish(("unknown", None)),
        }
    }
}
struct CancelBeforeAcceptance(Arc<Mutex<bool>>);
impl Drop for CancelBeforeAcceptance {
    fn drop(&mut self) {
        if let Ok(mut cancelled) = self.0.lock() {
            *cancelled = true;
        }
    }
}
impl Service {
    pub fn opener_available(&self) -> Result<bool, &'static str> {
        Ok(self.opener.program()?.is_some())
    }
    #[cfg(test)]
    pub(in crate::runtime) fn set_opener_for_test(&self, path: PathBuf) {
        *self.opener.fixture.lock().unwrap() = Some(path);
    }
    #[cfg(test)]
    pub(in crate::runtime) fn pause_opener_for_test(
        &self,
        after: bool,
    ) -> (std::sync::mpsc::Receiver<()>, std::sync::mpsc::Sender<()>) {
        let (entered, observed) = std::sync::mpsc::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let slot = if after {
            &self.opener.after
        } else {
            &self.opener.before
        };
        assert!(
            slot.lock()
                .unwrap()
                .replace(TestPause {
                    entered,
                    release: wait
                })
                .is_none()
        );
        (observed, release)
    }
    pub async fn open(
        self: &Arc<Self>,
        owner: Owner,
        id: Uuid,
        locality: Locality,
        local: bool,
    ) -> Result<State, &'static str> {
        if owner.actor.is_some() || !local {
            return Err("open_refused");
        }
        owner
            .publish(|| {
                let mut records = self.records.lock().map_err(|_| agents::Failure::Internal)?;
                records.expire(Instant::now());
                Ok(
                    match records
                        .active
                        .iter()
                        .find(|r| r.id == id && r.owner.same(&owner))
                    {
                        Some(r) if r.purpose == Purpose::Open && r.locality == locality => Ok(()),
                        Some(_) => Err("open_refused"),
                        None => Err(records.missing(&owner, id)),
                    },
                )
            })
            .map_err(|_| "changed")??;
        let program = self.opener.program()?.ok_or("open_unavailable")?;
        let permit = self.opener.permit()?;
        let (send, receive) = oneshot::channel();
        let cancelled = Arc::new(Mutex::new(false));
        let _cancel = CancelBeforeAcceptance(cancelled.clone());
        let service = self.clone();
        let runtime = tokio::runtime::Handle::current();
        #[cfg(test)]
        let before = self.opener.before.lock().unwrap().take();
        #[cfg(test)]
        let after = self.opener.after.lock().unwrap().take();
        std::thread::Builder::new()
            .name("soda-file-opener".into())
            .spawn(move || {
                let started = (|| -> Result<(Arc<Progress>, PathBuf, Instant), &'static str> {
                    let snapshot = owner
                        .publish(|| {
                            let mut records = service
                                .records
                                .lock()
                                .map_err(|_| agents::Failure::Internal)?;
                            records.expire(Instant::now());
                            Ok(records
                                .active
                                .iter()
                                .find(|r| r.id == id && r.owner.same(&owner))
                                .map(|r| (r.resolved.clone(), r.purpose, r.locality))
                                .ok_or_else(|| records.missing(&owner, id)))
                        })
                        .map_err(|_| "changed")??;
                    if snapshot.1 != Purpose::Open || snapshot.2 != locality {
                        return Err("open_refused");
                    }
                    let candidate = Candidate {
                        kind: sodashitsu_protocol::terminal_files::CandidateKind::Path,
                        value: snapshot.0.logical.to_str().ok_or("unavailable")?.to_owned(),
                    };
                    let current = runtime
                        .block_on(service.lookup(&owner, vec![candidate]))?
                        .pop()
                        .ok_or("unavailable")??;
                    if current.revision != snapshot.0.revision
                        || current.canonical != snapshot.0.canonical
                        || current.logical != snapshot.0.logical
                    {
                        return Err("changed");
                    }
                    if refused(&current) {
                        return Err("open_refused");
                    }
                    let progress = Progress::new();
                    #[cfg(test)]
                    if let Some(pause) = before {
                        pause.wait();
                    }
                    let accepted = owner
                        .publish(|| {
                            let mut records = service
                                .records
                                .lock()
                                .map_err(|_| agents::Failure::Internal)?;
                            records.expire(Instant::now());
                            let cancelled =
                                cancelled.lock().map_err(|_| agents::Failure::Internal)?;
                            if *cancelled || service.stopping.load(Ordering::Acquire) {
                                return Err(agents::Failure::Cancelled);
                            }
                            let Some(i) = records.active.iter().position(|r| {
                                r.id == id
                                    && r.owner.same(&owner)
                                    && r.purpose == Purpose::Open
                                    && r.locality == locality
                            }) else {
                                return Ok(Err(records.missing(&owner, id)));
                            };
                            let record = records.active.remove(i).unwrap();
                            records.accepted.push_back(Accepted {
                                id,
                                key: OwnerKey::of(&record.owner),
                                progress: AcceptedProgress::Open(progress.clone()),
                            });
                            Ok(Ok(Instant::now()))
                        })
                        .map_err(|_| "changed")??;
                    Ok((progress, current.canonical, accepted))
                })();
                match started {
                    Err(error) => {
                        if matches!(
                            error,
                            "changed"
                                | "open_refused"
                                | "not_found"
                                | "unsupported_kind"
                                | "size_limit"
                                | "timeout"
                        ) {
                            service.fail_prepared(&owner, id, error);
                        }
                        let _ = send.send(Err(error));
                    }
                    Ok((progress, path, accepted)) => {
                        let _ = send.send(Ok((progress.clone(), accepted)));
                        drop(owner);
                        drop(service);
                        drop(runtime);
                        #[cfg(test)]
                        if let Some(pause) = after {
                            pause.wait();
                        }
                        let _permit = permit;
                        let _observation = ObservationGuard(progress.clone());
                        #[cfg(unix)]
                        let child = Command::new(program)
                            .arg(path)
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .process_group(0)
                            .spawn();
                        #[cfg(windows)]
                        let child = {
                            let clean_path: std::borrow::Cow<'_, Path> = path
                                .to_str()
                                .and_then(|s| {
                                    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
                                        Some(std::borrow::Cow::Owned(PathBuf::from(format!(
                                            r"\\{rest}"
                                        ))))
                                    } else {
                                        s.strip_prefix(r"\\?\")
                                            .map(|r| std::borrow::Cow::Borrowed(Path::new(r)))
                                    }
                                })
                                .unwrap_or_else(|| std::borrow::Cow::Borrowed(path.as_path()));
                            Command::new(program)
                                .arg(clean_path.as_ref())
                                .stdin(Stdio::null())
                                .stdout(Stdio::null())
                                .stderr(Stdio::null())
                                .creation_flags(0x0000_0200 | 0x0800_0000)
                                .spawn()
                        };
                        let mut child = match child {
                            Ok(child) => child,
                            Err(_) => {
                                progress.finish(("failed", Some("open_failed")));
                                return;
                            }
                        };
                        let deadline = Instant::now() + OBSERVE;
                        let timer_progress = progress.clone();
                        if std::thread::Builder::new()
                            .name("soda-opener-observe".into())
                            .spawn(move || {
                                if let Some(remaining) =
                                    deadline.checked_duration_since(Instant::now())
                                {
                                    std::thread::sleep(remaining);
                                }
                                timer_progress.finish(("handed_off", None));
                            })
                            .is_err()
                        {
                            progress.finish(("unknown", None));
                        }
                        let status = child.wait();
                        finish_wait(&progress, deadline, Instant::now(), status);
                    }
                }
            })
            .map_err(|_| "unavailable")?;
        let (progress, accepted) = receive.await.map_err(|_| "unavailable")??;
        let mut updates = progress.sender.subscribe();
        loop {
            let current = *updates.borrow_and_update();
            if current.0 != "accepted" {
                return Ok(current);
            }
            let Some(remaining) = (accepted + OBSERVE).checked_duration_since(Instant::now())
            else {
                return Ok(current);
            };
            match tokio::time::timeout(remaining, updates.changed()).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => return Ok(("unknown", None)),
                Err(_) => return Ok(progress.current()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn refuses_executable_and_sensitive_names_on_both_sides_of_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("safe.sh");
        std::fs::write(&script, b"hello").unwrap();
        let resolve = |path: &Path| {
            lookup::resolve(
                &Candidate {
                    kind: sodashitsu_protocol::terminal_files::CandidateKind::Path,
                    value: path.to_str().unwrap().to_owned(),
                },
                None,
                None,
                "host",
                Instant::now() + Duration::from_secs(5),
            )
            .unwrap()
        };
        assert!(!refused(&resolve(&script)));
        let alias = dir.path().join("alias.DESKTOP");
        symlink(&script, &alias).unwrap();
        assert!(refused(&resolve(&alias)));
        let actual = dir.path().join("actual.JAR");
        std::fs::write(&actual, b"hello").unwrap();
        let alias2 = dir.path().join("safe.bin");
        symlink(&actual, &alias2).unwrap();
        assert!(refused(&resolve(&alias2)));
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o744)).unwrap();
        assert!(refused(&resolve(&script)));
        assert!(!refused(&resolve(dir.path())));
    }
    #[test]
    fn delayed_timer_cannot_turn_a_post_deadline_failure_into_failed() {
        use std::os::unix::process::ExitStatusExt;
        let progress = Progress::new();
        let deadline = Instant::now();
        finish_wait(
            &progress,
            deadline,
            deadline + Duration::from_millis(1),
            Ok(std::process::ExitStatus::from_raw(1 << 8)),
        );
        assert_eq!(progress.current(), ("handed_off", None));
        progress.finish(("failed", Some("open_failed")));
        assert_eq!(progress.current(), ("handed_off", None));
        let early = Progress::new();
        finish_wait(
            &early,
            deadline,
            deadline - Duration::from_millis(1),
            Ok(std::process::ExitStatus::from_raw(1 << 8)),
        );
        assert_eq!(early.current(), ("failed", Some("open_failed")));
    }
    #[test]
    fn four_reapers_are_bounded_and_stop_closes_admission() {
        let opener = Opener::new();
        let held: Vec<_> = (0..4).map(|_| opener.permit().unwrap()).collect();
        assert!(matches!(opener.permit(), Err("busy")));
        opener.stop();
        drop(held);
        assert!(matches!(opener.permit(), Err("unavailable")));
    }
}
