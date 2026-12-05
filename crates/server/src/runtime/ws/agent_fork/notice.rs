use serde::Serialize;
use std::{path::Path, sync::Arc};

const MAX_PATH_UNITS: usize = 1000;

#[derive(Default)]
pub(super) enum Plan {
    #[default]
    Off,
    Skipped(Reason),
    Waiting(Arc<str>),
    Sending,
    Sent,
    Partial,
    OutcomeUnknown,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum Status {
    Off,
    Waiting,
    Skipped { reason: Reason },
    Sent,
    Partial,
    OutcomeUnknown,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Reason {
    UnsafePath,
    Capacity,
    DetectionTimeout,
    ReadinessTimeout,
    AgentChanged,
    WrongEngine,
    ChildChanged,
    AuthorityLost,
    ServerStopping,
    NotWritten,
}

impl Plan {
    pub(super) fn for_checkout(selected: bool, worktree: &Path, source: &Path) -> Self {
        if !selected {
            return Self::Off;
        }
        let (Some(worktree), Some(source)) = (safe_path(worktree), safe_path(source)) else {
            return Self::Skipped(Reason::UnsafePath);
        };
        Self::Waiting(Arc::from(format!(
            "このセッションは、fork されました。作業フォルダは `{worktree}` です。元のフォルダ `{source}` のファイルは、変更しないでください（これまでの会話に出てくる絶対のパスは、元のフォルダを指しています。作業フォルダの同じ場所のファイルを使ってください）。"
        )))
    }

    pub(super) fn status(&self) -> Status {
        match self {
            Self::Off => Status::Off,
            Self::Skipped(reason) => Status::Skipped { reason: *reason },
            Self::Waiting(_) | Self::Sending => Status::Waiting,
            Self::Sent => Status::Sent,
            Self::Partial => Status::Partial,
            Self::OutcomeUnknown => Status::OutcomeUnknown,
        }
    }
}

fn safe_path(path: &Path) -> Option<&str> {
    if !path.is_absolute() {
        return None;
    }
    let path = path.to_str()?;
    if path.encode_utf16().take(MAX_PATH_UNITS + 1).count() > MAX_PATH_UNITS
        || path.chars().any(|character| {
            character.is_control()
                || matches!(character, '`' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                    | '\u{2066}'..='\u{2069}' | '\u{feff}')
        })
    {
        return None;
    }
    Some(path)
}

/// Preview the same path predicate used when constructing the actual notice.
pub(super) fn first_notice_available(source: &Path, target: Option<&Path>) -> Option<bool> {
    target.map(|target| safe_path(source).is_some() && safe_path(target).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::ws::agent_fork::{LaunchRequest, WorktreeStartRequest};
    use serde_json::json;
    use uuid::Uuid;

    #[test]
    fn optional_worktree_notice_requires_a_boolean_and_is_off_by_default() {
        let mut params = json!({
            "workspace_id": Uuid::from_u128(1),
            "pane_id": Uuid::from_u128(2),
            "run_id": Uuid::from_u128(3),
            "preview_id": Uuid::from_u128(4),
            "branch": "feature",
            "checkout_revision": "A".repeat(43),
        });
        assert!(
            !WorktreeStartRequest::parse(params.clone())
                .ok()
                .unwrap()
                .first_notice
        );
        for selected in [false, true] {
            params["first_notice"] = json!(selected);
            assert_eq!(
                WorktreeStartRequest::parse(params.clone())
                    .ok()
                    .unwrap()
                    .first_notice,
                selected
            );
        }
        for invalid in [json!(0), json!("true"), json!(null)] {
            params["first_notice"] = invalid;
            assert!(WorktreeStartRequest::parse(params.clone()).is_err());
        }
        params.as_object_mut().unwrap().remove("branch");
        params.as_object_mut().unwrap().remove("checkout_revision");
        params["first_notice"] = json!(true);
        assert!(LaunchRequest::parse(params).is_err());
    }

    #[test]
    fn only_an_explicit_choice_prepares_text_from_both_actual_paths() {
        let worktree = Path::new("/確認した worktree/feature");
        let source = Path::new("/実際のルート/リポジトリ");
        assert!(matches!(
            Plan::for_checkout(false, worktree, source),
            Plan::Off
        ));
        let Plan::Waiting(text) = Plan::for_checkout(true, worktree, source) else {
            panic!("verified paths can be used in the first notice");
        };
        assert!(text.contains("作業フォルダは `/確認した worktree/feature`"));
        assert!(text.contains(
            "元のフォルダ `/実際のルート/リポジトリ` のファイルは、変更しないでください"
        ));
        assert!(!text.chars().any(char::is_control));
    }

    #[test]
    fn confirmation_text_rejects_non_absolute_and_unsafe_paths_before_embedding_either() {
        let safe = Path::new("/tree");
        let too_long = format!("/{}", "🚀".repeat(500));
        for invalid in [
            "",
            "relative/path",
            "/repo`quoted",
            "/repo\nline",
            "/repo\tcontrol",
            "/repo\u{001b}",
            "/repo\u{2028}line",
            "/repo\u{202e}direction",
            "/repo\u{200b}zero",
            "/repo\u{feff}zero",
            &too_long,
        ] {
            assert!(matches!(
                Plan::for_checkout(true, Path::new(invalid), safe),
                Plan::Skipped(Reason::UnsafePath)
            ));
            assert!(matches!(
                Plan::for_checkout(true, safe, Path::new(invalid)),
                Plan::Skipped(Reason::UnsafePath)
            ));
        }
        let limit = format!("/a{}", "🚀".repeat(499));
        assert!(safe_path(Path::new(&limit)).is_some());
    }

    #[test]
    fn preview_availability_uses_both_paths_and_keeps_missing_target_unknown() {
        let safe = Path::new("/repo/work");
        assert_eq!(first_notice_available(safe, None), None);
        assert_eq!(
            first_notice_available(safe, Some(Path::new("/tree/feature"))),
            Some(true)
        );
        for bad in ["relative", "/bad`name", "/bad\nname", "/bad\u{202e}name"] {
            assert_eq!(
                first_notice_available(safe, Some(Path::new(bad))),
                Some(false)
            );
            assert_eq!(
                first_notice_available(Path::new(bad), Some(safe)),
                Some(false)
            );
        }
        let too_long = format!("/{}", "🚀".repeat(500));
        assert_eq!(
            first_notice_available(safe, Some(Path::new(&too_long))),
            Some(false)
        );
        assert_eq!(
            first_notice_available(Path::new(&too_long), Some(safe)),
            Some(false)
        );
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let non_utf8 = Path::new(std::ffi::OsStr::from_bytes(b"/non-utf8-\xff"));
            assert_eq!(first_notice_available(safe, Some(non_utf8)), Some(false));
            assert_eq!(first_notice_available(non_utf8, Some(safe)), Some(false));
        }
    }
}
