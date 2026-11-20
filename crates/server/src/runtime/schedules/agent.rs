use crate::runtime::{
    Error, Result, agents,
    panes::{Hub, PromptReadiness, PromptScope},
};
use sodashitsu_pty::InputWrite;
use sodashitsu_schedules::Completion;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const RETRY_OBSERVATION: Duration = Duration::from_millis(250);
const SETTLEMENT_TIME: Duration = Duration::from_secs(4);

pub(super) async fn run(panes: Arc<Hub>, scope: Arc<PromptScope>, deadline: Instant) -> Completion {
    let ended = async {
        tokio::select! {
            () = scope.scheduled_ended() => {},
            () = tokio::time::sleep_until(deadline.into()) => {},
        }
    };
    tokio::pin!(ended);
    let readiness = tokio::select! {
        biased;
        () = &mut ended => {
            scope.revoke_scheduled();
            return interrupted();
        }
        prepared = prepare(&panes, &scope) => match prepared {
            Ok(readiness) => readiness,
            Err(_) if !scope.eligible() => return interrupted(),
            Err(_) => return failed(),
        },
    };

    // Preparation only observes the foreground. Once the write is submitted,
    // wait for its receipt even after revocation so partial writes stay visible.
    let delivery = async {
        let input = panes
            .submit_scheduled_prompt(scope.clone(), readiness)
            .await?;
        Ok(input.wait().await)
    };
    tokio::pin!(delivery);
    let delivered = tokio::select! {
        biased;
        result = &mut delivery => result,
        () = &mut ended => {
            scope.revoke_scheduled();
            tokio::time::timeout(SETTLEMENT_TIME, delivery)
                .await
                .unwrap_or(Err(Error::OutcomeUnknown))
        }
    };
    match delivered {
        Ok(InputWrite::Written(_)) => Completion::AgentSent {
            output: "エージェントへ指示を送信しました".into(),
        },
        Ok(InputWrite::Partial(_) | InputWrite::Unknown) | Err(Error::OutcomeUnknown) => {
            Completion::AgentUnknown {
                output: "指示の配送を確定できませんでした".into(),
            }
        }
        _ if !scope.eligible() => interrupted(),
        _ => failed(),
    }
}

fn interrupted() -> Completion {
    Completion::Interrupted {
        output: "指示の実行を中断しました".into(),
    }
}

fn failed() -> Completion {
    Completion::Failed {
        output: "現在のエージェント入力欄へ送信できませんでした".into(),
    }
}

async fn prepare(panes: &Hub, scope: &Arc<PromptScope>) -> Result<PromptReadiness> {
    if !scope.eligible() {
        return Err(Error::Conflict);
    }
    let selected = panes.prompt_agent(scope.clone()).await?;
    let generation = selected.candidate.ok_or(Error::Conflict)?;
    let observed = loop {
        match scope.observe_idle_result(panes).await {
            Ok(Some(actor)) => break actor,
            Err(agents::Failure::Busy) => tokio::time::sleep(RETRY_OBSERVATION).await,
            Ok(None) | Err(_) => return Err(Error::Conflict),
        }
    };
    if !scope.eligible() {
        return Err(Error::Conflict);
    }
    Ok(PromptReadiness {
        generation,
        observed: Some(observed),
    })
}
