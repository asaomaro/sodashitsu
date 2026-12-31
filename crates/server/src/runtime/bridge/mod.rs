//! Private OS-authenticated bridge, owned by the actual server startup and drain.
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod dispatch;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(in crate::runtime) use dispatch::path_allowed;
#[cfg(target_os = "linux")]
mod endpoint;
#[cfg(target_os = "linux")]
mod graph_agent;
pub(in crate::runtime) mod io;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod link;
#[cfg(target_os = "linux")]
pub(in crate::runtime) mod local_tui;
pub(in crate::runtime) mod mux;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod peer;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(in crate::runtime) mod realm;
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
#[allow(dead_code)]
pub(in crate::runtime) mod realm {
    use crate::auth::Secret;
    use tokio::sync::watch;
    #[derive(Clone)]
    pub(in crate::runtime) struct Actor(());
    #[derive(Clone)]
    pub(in crate::runtime) struct WeakActor(());
    impl Actor {
        pub(in crate::runtime) fn current(&self) -> bool {
            false
        }
        pub(in crate::runtime) fn with_attachment<T>(
            &self,
            _publish: impl FnOnce() -> T,
        ) -> Option<T> {
            None
        }
        pub(in crate::runtime) fn secret(&self) -> Option<Secret> {
            None
        }
        pub(in crate::runtime) fn role(&self) -> sodashitsu_machines::control::Role {
            sodashitsu_machines::control::Role::TerminalClient
        }
        pub(in crate::runtime) fn downgrade(&self) -> WeakActor {
            WeakActor(())
        }
        pub(in crate::runtime) fn cancelled(&self) -> watch::Receiver<bool> {
            watch::channel(true).1
        }
    }
    impl WeakActor {
        pub(in crate::runtime) fn same_realm(&self, _other: &Self) -> bool {
            false
        }
        pub(in crate::runtime) fn current(&self) -> bool {
            false
        }
        pub(in crate::runtime) fn with_attachment<T>(
            &self,
            _publish: impl FnOnce() -> T,
        ) -> Option<T> {
            None
        }
        pub(in crate::runtime) fn owns_terminal_session(&self, _session: &Secret) -> bool {
            false
        }
        pub(in crate::runtime) fn with_shared_attachments<T>(
            _actors: &[&Self],
            _publish: impl FnOnce() -> T,
        ) -> Option<T> {
            None
        }
        pub(in crate::runtime) async fn ended(&self) {}
        pub(in crate::runtime) fn belongs_to(&self, _actor: &Actor) -> bool {
            false
        }
    }
}
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(in crate::runtime) mod service;
#[cfg(all(test, target_os = "linux"))]
mod service_tests;
#[cfg(target_os = "linux")]
pub(super) mod stdio;
pub(in crate::runtime) mod stream;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod summary;
#[cfg(all(test, target_os = "linux"))]
pub(in crate::runtime) mod test_client;

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub(in crate::runtime) fn path_allowed(
    method: &axum::http::Method,
    path: &str,
    kind: sodashitsu_machines::control::ChannelKind,
) -> bool {
    use axum::http::Method;
    use sodashitsu_machines::control::ChannelKind;
    fn canonical_id(text: &str) -> bool {
        uuid::Uuid::parse_str(text).is_ok_and(|id| !id.is_nil() && id.to_string() == text)
    }
    if kind == ChannelKind::Ws {
        return method == Method::GET && path == "/api/v1/ws";
    }
    if kind == ChannelKind::Desktop {
        return method == Method::GET && path == "/api/v1/desktop-share";
    }
    if kind == ChannelKind::Cdp {
        return method == Method::GET && path == "/api/v1/cdp-view";
    }
    if kind == ChannelKind::TerminalFileDownload {
        let fields: Vec<_> = path.split('/').collect();
        return method == Method::GET
            && matches!(fields.as_slice(), ["", "api", "v1", "terminal-files", "download", id] if canonical_id(id));
    }
    if kind == ChannelKind::OperatorRequests {
        use sodashitsu_tasks::machine_operator::{
            PATH, project_edit, project_exec, project_git_commit_diff, project_git_history,
            project_git_status, project_git_worktree_diff, project_memory, project_skill,
        };
        return method == Method::POST
            && (path == PATH
                || path == project_git_commit_diff::PATH
                || path == project_git_history::PATH
                || path == project_git_status::PATH
                || project_memory::Kind::from_path(path).is_some()
                || path == project_skill::PATH
                || path == project_git_worktree_diff::PATH
                || project_edit::Kind::from_path(path).is_some()
                || project_exec::Kind::from_path(path).is_some());
    }
    if kind != ChannelKind::Http {
        return false;
    }
    if method == Method::POST && super::http::git_body_limit(path).is_some() {
        return true;
    }
    if method == Method::GET && matches!(path, "/api/v1/state" | "/api/v1/session") {
        return true;
    }
    if method == Method::POST
        && matches!(
            path,
            "/api/v1/workspaces"
                | "/api/v1/workspace-operations"
                | "/api/v1/terminal-launch"
                | "/api/v1/files/scope"
                | "/api/v1/files/list"
                | "/api/v1/files/read"
                | "/api/v1/files/search"
                | "/api/v1/work/inspect"
                | "/api/v1/work/read"
                | "/api/v1/agents/observe"
                | "/api/v1/terminal-files/resolve"
                | "/api/v1/terminal-files/prepare"
                | "/api/v1/terminal-files/status"
                | "/api/v1/terminal-files/cancel"
        )
    {
        return true;
    }
    let fields: Vec<_> = path.split('/').collect();
    match fields.as_slice() {
        ["", "api", "v1", "workspaces", id] => method == Method::DELETE && canonical_id(id),
        ["", "api", "v1", "panes", id] => method == Method::GET && canonical_id(id),
        ["", "api", "v1", "panes", id, action] => {
            canonical_id(id)
                && ((method == Method::GET && *action == "status")
                    || (method == Method::POST && matches!(*action, "start" | "stop" | "resize")))
        }
        _ => false,
    }
}
