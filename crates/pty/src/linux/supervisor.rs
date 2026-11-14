use super::{SharedMaster, io::IoTasks, owned::OwnedChild};
use crate::{Cause, ExitReport, Limits};
use rustix::process::Signal;
use std::{
    os::unix::process::ExitStatusExt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::{
    sync::{mpsc, watch},
    time::{Instant, sleep, timeout_at},
};

pub(super) struct Controls {
    pub stop: watch::Receiver<bool>,
    pub faults: mpsc::Receiver<Cause>,
    pub closed: Arc<AtomicBool>,
    pub master: SharedMaster,
    pub cancel_writer: watch::Sender<bool>,
    pub closing_reader: watch::Sender<bool>,
    pub cancel_reader: watch::Sender<bool>,
    pub report: watch::Sender<Option<ExitReport>>,
}

impl Controls {
    fn close_master(&self) {
        self.master
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
    }
}
impl Drop for Controls {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        self.cancel_writer.send_replace(true);
        self.cancel_reader.send_replace(true);
        self.close_master();
    }
}

pub(super) async fn run(
    mut owned: OwnedChild,
    mut tasks: IoTasks,
    mut control: Controls,
    limits: Limits,
) {
    let mut faults_open = true;
    let mut cause = loop {
        match owned.group.observed_exit() {
            Ok(true) => break Cause::Exited,
            Err(_) => break Cause::OwnershipLost,
            Ok(false) => (),
        }
        if *control.stop.borrow_and_update() {
            break Cause::StopRequested;
        }
        tokio::select! { biased;
            changed = control.stop.changed() => {
                if changed.is_err() || *control.stop.borrow() { break Cause::StopRequested; }
            },
            cause = control.faults.recv(), if faults_open => {
                if let Some(cause) = cause { break cause; }
                faults_open = false;
            },
            signal = owned.notifications.as_mut().expect("pre-spawn subscription").recv() => {
                if signal.is_none() { break Cause::ReadIo; }
            },
        }
    };
    control.closed.store(true, Ordering::Release);
    control.cancel_writer.send_replace(true);
    control.closing_reader.send_replace(true);
    let deadline = Instant::now() + limits.shutdown_timeout;
    let mut group_signal_error = cause == Cause::OwnershipLost;
    let mut reap_timed_out = false;
    let status = if cause == Cause::OwnershipLost {
        None
    } else {
        group_signal_error |= owned.group.send(Signal::TERM).is_err();
        if !owned.group.owns_identifier() {
            cause = Cause::OwnershipLost;
            None
        } else {
            sleep(limits.grace).await;
            group_signal_error |= owned.group.final_kill().is_err();
            if owned.group.ownership_lost() {
                cause = Cause::OwnershipLost;
                None
            } else {
                match timeout_at(deadline, owned.reap()).await {
                    Ok(Ok(status)) => Some(status),
                    Ok(Err(_)) => {
                        if owned.group.ownership_lost() {
                            cause = Cause::OwnershipLost;
                            group_signal_error = true;
                        } else {
                            cause = Cause::ReadIo;
                        }
                        None
                    }
                    Err(_) => {
                        reap_timed_out = true;
                        None
                    }
                }
            }
        }
    };
    let leader_reaped = status.is_some();
    let code = status.as_ref().and_then(std::process::ExitStatus::code);
    let signal = status.as_ref().and_then(ExitStatusExt::signal);
    let io_result = tasks.finish(deadline).await;
    let io_drained = io_result.drained;
    control.cancel_reader.send_replace(true);
    let timed_out = io_result.timed_out || reap_timed_out;
    drop(owned);
    control.close_master();
    control.report.send_replace(Some(ExitReport {
        cause,
        code,
        signal,
        leader_reaped,
        io_drained,
        group_signal_error,
        timed_out,
    }));
}
