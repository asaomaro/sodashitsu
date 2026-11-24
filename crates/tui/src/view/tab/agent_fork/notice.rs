use super::{CallError, Connection, Location};
use sodashitsu_management_client::agent_fork::{Notice, NoticeSkip, NoticeStage};
use std::{borrow::Cow, time::Duration};
use tokio::time::{Instant, sleep_until};
use uuid::Uuid;

pub(super) async fn wait(
    connection: &mut Connection,
    operation: Uuid,
    child: Location,
    deadline: Instant,
) -> Notice {
    while Instant::now() < deadline {
        let reply = connection.notice_status(operation, child, deadline).await;
        if Instant::now() >= deadline {
            break;
        }
        match reply {
            Ok(notice) if notice.status == NoticeStage::Waiting => {}
            Ok(notice) => return notice,
            Err(CallError::Rejected(code)) if matches!(code.as_str(), "busy" | "capacity") => {}
            Err(_) => break,
        }
        sleep_until(deadline.min(Instant::now() + Duration::from_secs(1))).await;
    }
    Notice::UNAVAILABLE
}

pub(super) fn with_result(context: Cow<'static, str>, notice: Notice) -> Cow<'static, str> {
    let mut message = String::from(match notice.status {
        NoticeStage::Off => "First notice off",
        NoticeStage::Waiting => "First notice waiting",
        NoticeStage::Sent => "First notice sent",
        NoticeStage::Skipped => "First notice skipped",
        NoticeStage::Partial => "First notice partially written",
        NoticeStage::OutcomeUnknown => "First notice write outcome unknown",
        NoticeStage::Unavailable => "First notice status unavailable",
    });
    if let Some(reason) = notice.reason {
        message.push_str(" (");
        message.push_str(match reason {
            NoticeSkip::UnsafePath => "paths could not be included safely",
            NoticeSkip::Capacity => "notice service busy",
            NoticeSkip::DetectionTimeout => "Claude Code detection timed out",
            NoticeSkip::ReadinessTimeout => "safe input timed out",
            NoticeSkip::AgentChanged => "agent changed or used too early",
            NoticeSkip::WrongEngine => "different agent detected",
            NoticeSkip::ChildChanged => "child terminal run changed",
            NoticeSkip::AuthorityLost => "starting connection or login lost",
            NoticeSkip::ServerStopping => "the server stopped",
            NoticeSkip::NotWritten => "nothing written to the child",
        });
        message.push(')');
    }
    message.push_str(" / ");
    message.push_str(&context);
    Cow::Owned(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notice_result_and_reason_precede_the_long_checkout_path() {
        let context = format!(
            "Fork child is ready / Created path: /{}",
            "long/".repeat(50)
        );
        let result = with_result(
            Cow::Owned(context.clone()),
            Notice {
                status: NoticeStage::Skipped,
                reason: Some(NoticeSkip::UnsafePath),
            },
        );
        assert!(result[..80].contains("First notice skipped (paths could not be included safely)"));
        assert!(result.ends_with(&context));
        let unknown = with_result(Cow::Owned(context), Notice::UNAVAILABLE);
        assert!(unknown.starts_with("First notice status unavailable / Fork child is ready"));
    }
}
