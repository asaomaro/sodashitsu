use crate::connection::{
    Endpoint,
    schedules::{Change, ScheduleError},
};
use sodashitsu_schedules::{Document, Id};
use tokio::{
    sync::mpsc,
    time::{Duration, sleep},
};

pub(in crate::view::tab) enum Command {
    Refresh,
    Change(Change),
    Close,
}
pub(in crate::view::tab) enum Event {
    Snapshot(Document, crate::connection::schedules::Targets),
    Changed(Result<Id, ScheduleError>, bool),
    Disconnected,
}

pub(in crate::view::tab) async fn run(
    endpoint: Endpoint,
    cookie: String,
    mut commands: mpsc::Receiver<Command>,
    events: mpsc::Sender<Event>,
) {
    async fn snapshot(
        session: &mut crate::connection::schedules::Session,
        events: &mpsc::Sender<Event>,
    ) -> bool {
        let Ok(targets) = session.graph().await else {
            return false;
        };
        let Ok(document) = session.refresh().await else {
            return false;
        };
        events
            .send(Event::Snapshot(document, targets))
            .await
            .is_ok()
    }
    async fn wait_retry(
        commands: &mut mpsc::Receiver<Command>,
        events: &mpsc::Sender<Event>,
    ) -> bool {
        let timer = sleep(Duration::from_secs(1));
        tokio::pin!(timer);
        loop {
            tokio::select! {
                _ = &mut timer => return true,
                command = commands.recv() => match command {
                    Some(Command::Close) | None => return false,
                    Some(Command::Refresh) => (),
                    Some(Command::Change(_)) => if events.send(Event::Changed(Err(ScheduleError::Unavailable), false)).await.is_err() { return false; },
                }
            }
        }
    }
    loop {
        let mut session = match endpoint.connect_schedules(&cookie).await {
            Ok(session) => session,
            Err(_) => {
                if events.send(Event::Disconnected).await.is_err() {
                    return;
                }
                if !wait_retry(&mut commands, &events).await {
                    return;
                }
                continue;
            }
        };
        if !snapshot(&mut session, &events).await {
            if events.send(Event::Disconnected).await.is_err() {
                return;
            }
            if !wait_retry(&mut commands, &events).await {
                return;
            }
            continue;
        }
        loop {
            let failed = tokio::select! {
                update = session.next_revision() => update.is_err() || !snapshot(&mut session, &events).await,
                command = commands.recv() => match command {
                    Some(Command::Refresh) => !snapshot(&mut session, &events).await,
                    Some(Command::Change(change)) => {
                        let run = matches!(change, Change::Run(_));
                        let result = session.change(change).await.map(|receipt| receipt.id);
                        let disconnected = matches!(result, Err(ScheduleError::OutcomeUnknown | ScheduleError::Unavailable));
                        if events.send(Event::Changed(result, run)).await.is_err() { return; }
                        disconnected || !snapshot(&mut session, &events).await
                    },
                    Some(Command::Close) | None => { session.close().await; return; }
                }
            };
            if failed {
                if events.send(Event::Disconnected).await.is_err() {
                    return;
                }
                if !wait_retry(&mut commands, &events).await {
                    return;
                }
                break;
            }
        }
    }
}
