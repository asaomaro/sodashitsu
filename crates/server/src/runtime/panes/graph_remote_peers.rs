//! A-owned observations for machines named by saved graph nodes.
use super::super::Job;
use crate::runtime::machines::{
    graph_observer::Observer,
    manager::{Handle, Phase},
};
use std::{collections::BTreeSet, time::Duration};
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

pub(super) struct Peer {
    pub worker: Uuid,
    pub panes: BTreeSet<Uuid>,
    pub stop: watch::Sender<bool>,
}
impl Drop for Peer {
    fn drop(&mut self) {
        self.stop.send_replace(true);
    }
}

pub(super) fn start(
    tasks: &mut tokio::task::JoinSet<()>,
    manager: Handle,
    machine: Uuid,
    worker: Uuid,
    panes: BTreeSet<Uuid>,
    tail_lock: std::sync::Arc<tokio::sync::Semaphore>,
    hard: watch::Sender<Uuid>,
    send: mpsc::WeakSender<Job>,
) -> Peer {
    let (stop, mut stopped) = watch::channel(false);
    let desired = panes.clone();
    let handle = stop.clone();
    tasks.spawn(async move {
        let mut delay = Duration::from_secs(1);
        loop {
            if *stopped.borrow() { break; }
            let online = manager.registry().ok().and_then(|(_, rows)| rows.into_iter().find(|row| row.profile.id() == machine && matches!(row.phase, Phase::Online { .. })));
            let observed = online.as_ref().and_then(|row| match row.phase { Phase::Online { connection, peer } => Some((row.epoch.generation(), connection, peer)), _ => None });
            if let Some(row) = online {
                let generation = row.epoch.generation();
                let opened = tokio::select! { biased;
                    changed = stopped.changed() => { let _ = changed; break; },
                    opened = tokio::time::timeout(Duration::from_secs(10), Observer::open(&manager, machine, generation, desired.iter().copied().collect(), tail_lock.clone(), hard.clone())) => opened.ok().and_then(Result::ok),
                };
                if let Some(mut observer) = opened {
                    delay = Duration::from_secs(1);
                    'online: loop {
                        for pane in &desired {
                            let sample = tokio::select! { biased;
                                changed = stopped.changed() => { let _ = changed; break 'online; },
                                sample = observer.sample(*pane) => match sample { Ok(sample) => sample, Err(_) => break 'online },
                            };
                            let Some(queue) = send.upgrade() else { return; };
                            tokio::select! { biased;
                                changed = stopped.changed() => { let _ = changed; break 'online; },
                                result = queue.send(Job::GraphRemoteObserved { machine, worker, pane: *pane, sample }) => if result.is_err() { return; },
                            }
                            tokio::select! { biased;
                                changed = stopped.changed() => { let _ = changed; break 'online; },
                                _ = tokio::time::sleep(Duration::from_millis(250)) => {},
                            }
                        }
                        if desired.is_empty() { break; }
                    }
                    observer.close().await;
                }
            }
            if let Some(queue) = send.upgrade() {
                let _ = queue.send(Job::GraphRemoteUnavailable { machine, worker }).await;
            } else { return; }
            let mut changes = manager.changes();
            let sleep = tokio::time::sleep(delay);tokio::pin!(sleep);
            loop {
                tokio::select! { biased;
                    changed = stopped.changed() => { let _ = changed; return; },
                    _ = &mut sleep => break,
                    changed = changes.changed() => {
                        if changed.is_err() { return; }
                        let current = manager.registry().ok().and_then(|(_, rows)| rows.into_iter().find(|row| row.profile.id() == machine).and_then(|row| match row.phase { Phase::Online { connection, peer } => Some((row.epoch.generation(), connection, peer)), _ => None }));
                        if current.is_some() && current != observed { break; }
                    }
                }
            }
            delay = (delay * 2).min(Duration::from_secs(30));
        }
    });
    Peer {
        worker,
        panes,
        stop: handle,
    }
}
