use crate::{Error, FilePath, Id, Result, Version, codec::dto, limits};
crate::codec::string_enum!(State {
    Idle => "idle",
    Queued => "queued",
    Writing => "writing",
    Committed => "committed",
    Saved => "saved",
    Failed => "failed",
    Cancelled => "cancelled",
    Unknown => "unknown",
});
impl State {
    pub fn terminal(self) -> bool {
        matches!(
            self,
            Self::Saved | Self::Failed | Self::Cancelled | Self::Unknown
        )
    }
}
crate::codec::string_enum!(Effect {
    None => "none",
    Replaced => "replaced",
    Unknown => "unknown",
});
crate::codec::string_enum!(ErrorCode {
    FileInvalid => "file_invalid",
    FileNotFound => "file_not_found",
    FileUnsupported => "file_unsupported",
    FileChanged => "file_changed",
    FileStale => "file_stale",
    FileBusy => "file_busy",
    FileCancelled => "file_cancelled",
    FileIo => "file_io",
    FileInternal => "file_internal",
    FileTimeout => "file_timeout",
    FileResultUnknown => "file_result_unknown",
});
fn validate(v: &WriteStatus) -> Result<()> {
    let valid = match v.state {
        State::Idle | State::Queued | State::Writing | State::Committed => {
            v.effect == Effect::None
                && !v.cleanup_incomplete
                && v.error.is_none()
                && v.version.is_none()
        }
        State::Saved => {
            v.effect == Effect::Replaced
                && !v.cleanup_incomplete
                && v.error.is_none()
                && v.version.is_some()
        }
        State::Failed => {
            v.effect != Effect::Unknown
                && v.error.is_some()
                && v.error != Some(ErrorCode::FileResultUnknown)
                && v.version.is_none()
        }
        State::Cancelled => {
            v.effect == Effect::None
                && v.error == Some(ErrorCode::FileCancelled)
                && v.version.is_none()
        }
        State::Unknown => v.error == Some(ErrorCode::FileResultUnknown) && v.version.is_none(),
    };
    if valid { Ok(()) } else { Err(Error::Invalid) }
}
dto!(WriteStatus,limits::SMALL_BYTES,{document_id:Id,path:FilePath,state:State,effect:Effect,cleanup_incomplete:bool,error:Option<ErrorCode>,version:Option<Version>},validate);
