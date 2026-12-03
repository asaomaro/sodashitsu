//! Dedicated desktop starts share the operator launch owner and capacity.
use super::{Broker, OperatorLaunch, launch};
use crate::runtime::{
    desktop_conversation::OperationReceipt,
    lifecycle::{ConnectionGrant, Status},
    storage::StateFiles,
};
use sodashitsu_domain::{DesktopBinding, DesktopEngine};
use sodashitsu_persist::{Kind, file::ParentDir, operation::Context};
use sodashitsu_protocol::{
    agent_report,
    desktop_conversation::{Engine, Outcome},
};
use sodashitsu_tasks::{
    InitialLaunch,
    operator::{Activation, LaunchFailure, Location},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::OwnedSemaphorePermit;
use uuid::Uuid;

type Result<T> = std::result::Result<T, LaunchFailure>;

pub(in crate::runtime) struct LaunchJob {
    broker: Arc<Broker>,
    files: Arc<StateFiles>,
    connection: ConnectionGrant,
    receipt: OperationReceipt,
    pub(super) revision: Option<Uuid>,
    engine: Engine,
    path: PathBuf,
    deadline: Instant,
    slot: Arc<OwnedSemaphorePermit>,
    finished: AtomicBool,
}

impl Broker {
    pub(in crate::runtime) fn hold_desktop_action(&self) -> Option<OwnedSemaphorePermit> {
        self.prompt_slots.clone().try_acquire_owned().ok()
    }

    pub(in crate::runtime) async fn desktop_engines(&self, directory: PathBuf) -> Vec<Engine> {
        let search = self.launch_path();
        tokio::task::spawn_blocking(move || {
            let Ok(cancel) = sodashitsu_tasks::Cancellation::new(Duration::from_secs(2)) else {
                return Vec::new();
            };
            [Engine::Claude, Engine::Codex]
                .into_iter()
                .filter(|&engine| {
                    InitialLaunch::interactive(&directory, report_engine(engine), &search, &cancel)
                        .is_ok_and(|launch| {
                            sodashitsu_pty::NativeExecutable::open(launch.program()).is_ok()
                        })
                })
                .collect()
        })
        .await
        .unwrap_or_default()
    }

    pub(in crate::runtime) fn start_desktop(
        self: &Arc<Self>,
        files: Arc<StateFiles>,
        connection: ConnectionGrant,
        receipt: OperationReceipt,
        revision: Option<Uuid>,
        engine: Engine,
    ) {
        let Ok(slot) = self.launch_slots.clone().try_acquire_owned() else {
            receipt.finish(Outcome::Failed);
            return;
        };
        let path = files
            .directory()
            .join("desktop-work")
            .join(receipt.device.to_string());
        self.panes
            .launch_operator_job(Arc::new(OperatorLaunch::Desktop(LaunchJob {
                broker: self.clone(),
                files,
                connection,
                receipt,
                revision,
                engine,
                path,
                deadline: Instant::now() + launch::LAUNCH_TIME,
                slot: Arc::new(slot),
                finished: AtomicBool::new(false),
            })));
    }
}

impl LaunchJob {
    pub(in crate::runtime) fn device(&self) -> Uuid {
        self.receipt.device
    }

    pub(in crate::runtime) fn expected_revision(&self) -> Option<Uuid> {
        self.revision
    }

    pub(in crate::runtime) fn binding(&self, location: Location) -> DesktopBinding {
        DesktopBinding {
            device_id: self.receipt.device,
            binding_revision: self.receipt.operation,
            engine: match self.engine {
                Engine::Claude => DesktopEngine::Claude,
                Engine::Codex => DesktopEngine::Codex,
            },
            workspace_id: location.workspace.as_uuid(),
            tab_id: location.tab.as_uuid(),
            pane_id: location.pane.as_uuid(),
            run_id: location.run.as_uuid(),
        }
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn deadline(&self) -> Instant {
        self.deadline
    }

    pub(super) fn active(&self) -> bool {
        !self.finished.load(Ordering::Acquire)
    }

    pub(super) fn check(&self) -> Result<()> {
        if !self.active()
            || self.broker.clients.status() != Status::Running
            || Instant::now() >= self.deadline
            || self.connection.check().is_err()
        {
            return Err(LaunchFailure::Cancelled);
        }
        Ok(())
    }

    pub(super) async fn prepare(&self, existing: Option<InitialLaunch>) -> Result<InitialLaunch> {
        self.check()?;
        let files = self.files.clone();
        let device = self.device();
        let engine = report_engine(self.engine);
        let search = self.broker.launch_path();
        let result = launch::prepare_io(
            &self.broker,
            self.deadline,
            &self.connection,
            None,
            self.slot.clone(),
            move |context, cancel| {
                let directory = working_directory(&files, context, device, existing.is_none())?;
                let identity = directory
                    .metadata(context)
                    .map_err(directory_error)?
                    .identity;
                let initial = match existing {
                    Some(initial) => {
                        initial
                            .revalidate(&search, cancel)
                            .map_err(launch::preparation_failure)?;
                        initial
                    }
                    None => {
                        let initial =
                            InitialLaunch::interactive(directory.path(), engine, &search, cancel)
                                .map_err(launch::preparation_failure)?;
                        sodashitsu_pty::NativeExecutable::open(initial.program())
                            .map_err(|_| LaunchFailure::EngineUnavailable)?;
                        initial
                            .require_private_root(files.directory())
                            .map_err(launch::preparation_failure)?
                    }
                };
                if !initial.matches_directory(identity.device, identity.inode) {
                    return Err(LaunchFailure::ProjectChanged);
                }
                directory.verify_current(context).map_err(directory_error)?;
                Ok(initial)
            },
        )
        .await?;
        self.check()?;
        result
    }

    pub(super) fn finish(&self, result: Activation) {
        if !self.finished.swap(true, Ordering::AcqRel) {
            self.receipt.finish(match result {
                Activation::Launched(_) => Outcome::Started,
                Activation::Failed(_) => Outcome::Failed,
                Activation::Unknown => Outcome::Unknown,
            });
        }
    }
}

fn report_engine(engine: Engine) -> agent_report::Engine {
    match engine {
        Engine::Claude => agent_report::Engine::Claude,
        Engine::Codex => agent_report::Engine::Codex,
    }
}

fn working_directory<'a>(
    files: &StateFiles,
    context: &'a Context,
    device: Uuid,
    create: bool,
) -> Result<ParentDir<'a>> {
    let mut parent = files
        .checked_parent(context)
        .map_err(|_| LaunchFailure::ProjectChanged)?;
    for component in ["desktop-work".to_owned(), device.to_string()] {
        let path = Path::new(&component);
        parent = if create {
            ParentDir::create_child_private(context, &parent, path).map(|(child, _)| child)
        } else {
            ParentDir::open_child(context, &parent, path)
        }
        .map_err(directory_error)?;
        if parent.metadata(context).map_err(directory_error)?.mode & 0o077 != 0 {
            return Err(LaunchFailure::ProjectChanged);
        }
    }
    Ok(parent)
}

fn directory_error(error: sodashitsu_persist::Error) -> LaunchFailure {
    match error.kind {
        Kind::Cancelled | Kind::TimedOut => LaunchFailure::Cancelled,
        _ => LaunchFailure::ProjectChanged,
    }
}
