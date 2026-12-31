#[cfg(not(target_os = "linux"))]
use super::State;
#[cfg(target_os = "linux")]
use super::{Origin, State, Target};
use crate::runtime::{Error, Result, lifecycle::ConnectionGrant};
use sodashitsu_domain::{Direction, Edit, EditOutcome};
use sodashitsu_persist::operation::Outcome;
use sodashitsu_protocol::terminal_launch::{Cwd, Intent, Reply, Request, Source};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(not(target_os = "linux"))]
#[derive(Clone)]
pub(super) struct Target {
    pub(super) opened: PathBuf,
}
#[cfg(not(target_os = "linux"))]
impl Target {
    pub(super) fn directory(&self, _deadline: std::time::Instant) -> (PathBuf, bool) {
        (self.opened.clone(), true)
    }
}

#[derive(Clone)]
pub(super) struct LaunchDefaults {
    current: Option<PathBuf>,
    home: Option<PathBuf>,
    shell: Option<String>,
}
impl LaunchDefaults {
    pub(super) fn capture() -> Self {
        let absolute = |p: PathBuf| p.is_absolute().then_some(p);
        #[cfg(target_os = "linux")]
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .and_then(absolute)
            .or_else(|| {
                nix::unistd::User::from_uid(nix::unistd::getuid())
                    .ok()
                    .flatten()
                    .and_then(|u| absolute(u.dir))
            });
        #[cfg(not(target_os = "linux"))]
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .and_then(absolute);
        #[cfg(unix)]
        let shell = std::env::var("SHELL")
            .ok()
            .filter(|s| Path::new(s).is_absolute() && !s.contains('\0'))
            .or_else(|| Some("/bin/sh".into()));
        #[cfg(not(unix))]
        let shell = {
            let pwsh = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
            if Path::new(pwsh).is_file() {
                Some(pwsh.into())
            } else {
                std::env::var("COMSPEC")
                    .ok()
                    .filter(|s| Path::new(s).is_absolute() && !s.contains('\0'))
                    .or_else(|| Some(r"C:\Windows\System32\cmd.exe".into()))
            }
        };
        let current = std::env::current_dir().ok().and_then(absolute);
        #[cfg(not(unix))]
        let current = {
            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf));
            match (current, exe_dir) {
                (Some(cur), Some(dir)) if cur == dir => home.clone().or(Some(cur)),
                (cur, _) => cur,
            }
        };
        Self {
            current,
            home,
            shell,
        }
    }
}
fn run_matches(source: &Source, last: Option<uuid::Uuid>, active: bool) -> bool {
    source.run_id == last && source.running == active
}
pub(super) fn usable(path: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        path.is_absolute()
            && std::fs::metadata(path).is_ok_and(|m| m.is_dir())
            && nix::unistd::faccessat(
                nix::fcntl::AT_FDCWD,
                path,
                nix::unistd::AccessFlags::X_OK,
                nix::fcntl::AtFlags::AT_EACCESS,
            )
            .is_ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        path.is_absolute() && std::fs::metadata(path).is_ok_and(|m| m.is_dir())
    }
}
pub(super) fn resolve_cwd(
    policy: &Cwd,
    target: Option<&Target>,
    defaults: &LaunchDefaults,
    deadline: std::time::Instant,
    usable: impl Fn(&Path) -> bool,
) -> (Option<PathBuf>, bool) {
    let fallback = || {
        [defaults.current.clone(), defaults.home.clone()]
            .into_iter()
            .flatten()
            .find(|p| usable(p))
    };
    let desired = match policy {
        #[cfg(target_os = "linux")]
        Cwd::Follow { .. } => target.and_then(|t| {
            let first = t.directory(deadline).0;
            if usable(&first) {
                return Some(first);
            }
            let mut hint = t.clone();
            hint.terminal = None;
            let second = hint.directory(deadline).0;
            if usable(&second) {
                return Some(second);
            }
            hint.origin.cwd_hint = None;
            let saved = hint.directory(deadline).0;
            usable(&saved).then_some(saved)
        }),
        #[cfg(not(target_os = "linux"))]
        Cwd::Follow { .. } => {
            let _ = deadline;
            target.and_then(|t| usable(&t.opened).then(|| t.opened.clone()))
        }
        Cwd::Home {} => defaults.home.clone(),
        Cwd::Current {} => defaults.current.clone(),
        Cwd::Path { path } => {
            if path == "~" {
                defaults.home.clone()
            } else if let Some(tail) = path.strip_prefix("~/") {
                defaults.home.as_ref().map(|home| home.join(tail))
            } else {
                Some(PathBuf::from(path))
            }
        }
    };
    let selected = desired.filter(|p| usable(p));
    let was_fallback = selected.is_none() && !matches!(policy, Cwd::Follow { .. });
    (selected.or_else(fallback), was_fallback)
}
impl State {
    pub(super) async fn launch_source(
        &mut self,
        source: &Source,
        intent: &Intent,
    ) -> Result<Target> {
        let doc = self.current()?;
        let (workspace, tab) = doc
            .snapshot()
            .workspaces
            .iter()
            .find_map(|w| {
                w.tabs
                    .iter()
                    .find(|t| t.panes.iter().any(|p| p.id == source.pane_id))
                    .map(|t| (w, t))
            })
            .ok_or(Error::Conflict)?;
        match intent {
            Intent::AddTab { workspace_id } if *workspace_id != workspace.id => {
                return Err(Error::Conflict);
            }
            Intent::SplitPane { pane_id, .. } if *pane_id != source.pane_id => {
                return Err(Error::Conflict);
            }
            _ => {}
        }
        let slot = self.slots.get_mut(&source.pane_id).ok_or(Error::Conflict)?;
        slot.refresh().await?;
        if !run_matches(
            source,
            slot.run_id,
            source.run_id.is_some_and(|run| slot.active_run(run)),
        ) {
            return Err(Error::Conflict);
        }
        let saved = tab
            .panes
            .iter()
            .find(|p| p.id == source.pane_id)
            .and_then(|p| p.content.terminal())
            .map(|(cwd, _)| PathBuf::from(cwd))
            .ok_or(Error::Conflict)?;
        #[cfg(target_os = "linux")]
        {
            let handle = if source.running {
                slot.handle.as_ref()
            } else {
                None
            };
            Ok(Target {
                origin: Origin {
                    workspace: workspace.id,
                    terminal: source.run_id.map(|run| (source.pane_id, run)),
                    cwd_hint: handle.and_then(|h| h.directory_hint()),
                    opened: saved,
                },
                terminal: handle.map(|h| h.directory_probe()),
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(Target { opened: saved })
        }
    }
    /// Resolve the app tab's real initial worker by the same bounded cwd and
    /// shell policy used for ordinary terminal launches.
    pub(super) async fn app_worker(
        &self,
        document: &sodashitsu_domain::SessionDocument,
        workspace_id: uuid::Uuid,
    ) -> Result<(String, String)> {
        let workspace = document
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == workspace_id)
            .ok_or(Error::NotFound)?;
        let project_required = workspace.project_dir.is_some();
        let path = workspace
            .project_dir
            .as_ref()
            .unwrap_or(&workspace.cwd)
            .clone();
        let defaults = self.launch_defaults.clone();
        let op = self
            .graph_worktrees
            .operations
            .start(Duration::from_secs(2), move |context| {
                Ok(resolve_cwd(
                    &Cwd::Path { path },
                    None,
                    &defaults,
                    context.deadline(),
                    usable,
                ))
            })
            .map_err(|_| Error::Busy)?;
        let (cwd, used_fallback) = match op.wait().await {
            Outcome::Finished(Ok(value)) => value,
            _ => return Err(Error::Unavailable),
        };
        if project_required && used_fallback {
            return Err(Error::Unavailable);
        }
        let cwd = cwd
            .and_then(|p| p.to_str().map(str::to_owned))
            .ok_or(Error::Unavailable)?;
        let shell = self
            .launch_defaults
            .shell
            .clone()
            .ok_or(Error::Unavailable)?;
        Ok((cwd, shell))
    }
    pub(super) async fn terminal_launch(
        &mut self,
        request: Request,
        grant: ConnectionGrant,
    ) -> Result<serde_json::Value> {
        grant.check()?;
        let source = match &request.cwd {
            Cwd::Follow {
                source: Some(source),
            } => Some(source.clone()),
            _ => None,
        };
        let target = match &source {
            Some(source) => Some(self.launch_source(source, &request.intent).await?),
            None => None,
        };
        let defaults = self.launch_defaults.clone();
        let policy = request.cwd.clone();
        #[cfg(target_os = "linux")]
        let (cwd, cwd_fallback) = {
            let op = self
                .graph_worktrees
                .operations
                .start(Duration::from_secs(2), move |context| {
                    Ok(resolve_cwd(
                        &policy,
                        target.as_ref(),
                        &defaults,
                        context.deadline(),
                        usable,
                    ))
                })
                .map_err(|_| Error::Busy)?;
            match op.wait().await {
                Outcome::Finished(Ok(value)) => value,
                _ => return Err(Error::Unavailable),
            }
        };
        #[cfg(not(target_os = "linux"))]
        let (cwd, cwd_fallback) = {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            tokio::task::spawn_blocking(move || {
                resolve_cwd(&policy, target.as_ref(), &defaults, deadline, usable)
            })
            .await
            .map_err(|_| Error::Unavailable)?
        };
        let cwd = cwd
            .and_then(|p| p.to_str().map(str::to_owned))
            .ok_or(Error::Unavailable)?;
        let shell = self
            .launch_defaults
            .shell
            .clone()
            .ok_or(Error::Unavailable)?;
        grant.check()?;
        if let Some(source) = &source {
            self.launch_source(source, &request.intent).await?;
        }
        grant.check()?;
        self.clients.themes.activity(grant.id());
        self.theme_launch = grant.normal_session();
        let result = async {
            Ok::<_, Error>(match request.intent {
                Intent::CreateWorkspace {} => {
                    let f = self.create_workspace(cwd, shell).await?;
                    Reply {
                        workspace_id: f.workspace_id,
                        tab_id: f.tab_id,
                        pane_id: f.pane_id,
                        split_id: None,
                        cwd_fallback,
                    }
                }
                intent => {
                    let doc = self.current()?;
                    let (workspace_id, tab_id, edit) = match intent {
                        Intent::AddTab { workspace_id } => (
                            workspace_id,
                            None,
                            Edit::AddTab {
                                workspace_id,
                                cwd,
                                shell,
                            },
                        ),
                        Intent::SplitPane {
                            pane_id,
                            direction,
                            ratio,
                        } => {
                            let (w, t) = doc
                                .snapshot()
                                .workspaces
                                .iter()
                                .find_map(|w| {
                                    w.tabs
                                        .iter()
                                        .find(|t| t.panes.iter().any(|p| p.id == pane_id))
                                        .map(|t| (w.id, t.id))
                                })
                                .ok_or(Error::Conflict)?;
                            (
                                w,
                                Some(t),
                                Edit::SplitPane {
                                    pane_id,
                                    direction: match direction {
                                        sodashitsu_protocol::terminal_launch::Direction::Right => {
                                            Direction::Right
                                        }
                                        sodashitsu_protocol::terminal_launch::Direction::Down => {
                                            Direction::Down
                                        }
                                    },
                                    ratio,
                                    cwd,
                                    shell,
                                },
                            )
                        }
                        Intent::CreateWorkspace {} => unreachable!(),
                    };
                    let change = Self::plan_edit(&doc, edit)?;
                    let (tab_id, pane_id, split_id) = match change.outcome {
                        EditOutcome::Tab { tab_id, pane_id } => (tab_id, pane_id, None),
                        EditOutcome::Split { pane_id, split_id } => {
                            (tab_id.ok_or(Error::Internal)?, pane_id, Some(split_id))
                        }
                        _ => return Err(Error::Internal),
                    };
                    grant.check()?;
                    self.apply_change_report(doc, change).await.result?;
                    Reply {
                        workspace_id,
                        tab_id,
                        pane_id,
                        split_id,
                        cwd_fallback,
                    }
                }
            })
        }
        .await;
        self.theme_launch = false;
        let reply = result?;
        serde_json::to_value(reply).map_err(|_| Error::Internal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;
    #[test]
    fn policy_resolution_and_invalid_directory_fallback() {
        let defaults = LaunchDefaults {
            current: Some("/current".into()),
            home: Some("/home/user".into()),
            shell: Some("/bin/sh".into()),
        };
        let valid =
            |p: &Path| matches!(p.to_str(), Some("/current" | "/home/user" | "/home/user/a"));
        let resolve = |p: Cwd| resolve_cwd(&p, None, &defaults, std::time::Instant::now(), valid);
        assert_eq!(resolve(Cwd::Home {}), (Some("/home/user".into()), false));
        assert_eq!(resolve(Cwd::Current {}), (Some("/current".into()), false));
        assert_eq!(
            resolve(Cwd::Path { path: "~/a".into() }),
            (Some("/home/user/a".into()), false)
        );
        assert_eq!(
            resolve(Cwd::Path {
                path: "relative".into()
            }),
            (Some("/current".into()), true)
        );
        assert_eq!(
            resolve(Cwd::Follow { source: None }),
            (Some("/current".into()), false)
        );
    }
    #[test]
    fn stale_or_restarted_source_is_rejected() {
        let pane = Uuid::from_u128(1);
        let run = Uuid::from_u128(2);
        let source = Source {
            pane_id: pane,
            run_id: Some(run),
            running: true,
        };
        assert!(run_matches(&source, Some(run), true));
        assert!(!run_matches(&source, Some(run), false));
        assert!(!run_matches(&source, Some(Uuid::from_u128(3)), true));
        let stopped = Source {
            running: false,
            ..source
        };
        assert!(run_matches(&stopped, Some(run), false));
        assert!(!run_matches(&stopped, Some(run), true));
    }
}
