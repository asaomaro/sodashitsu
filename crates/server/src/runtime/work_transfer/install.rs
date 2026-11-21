//! Keep the native history write and both permits with the physical worker.
use super::*;
use crate::runtime::{agent_usage, panes::Source, work_binding::Project};
use sodashitsu_persist::TargetEffect;
use sodashitsu_protocol::agent_transfer::{Install, InstallResult};

pub(in crate::runtime) struct ReadyInstall {
    project: Project,
    request: Install,
    result: InstallResult,
}

impl ReadyInstall {
    pub(in crate::runtime) fn encode(&self, id: u32) -> Result<String> {
        self.result
            .encode(id, &self.request)
            .map_err(|_| agents::Failure::Internal.into())
    }

    pub(in crate::runtime) fn publish<T>(
        &self,
        source: &Source,
        owner: &Owner,
        apply: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        match import::gate(&self.project, source, owner, apply) {
            Err(Failure::Agent(agents::Failure::Changed))
                if matches!(self.result, InstallResult::Installed { .. }) =>
            {
                Err(Failure::ResultUnknown)
            }
            result => result,
        }
    }
}

impl Broker {
    pub(in crate::runtime) async fn install_history(
        &self,
        owner: &Owner,
        source: Source,
        request: Install,
        received_in: Option<Project>,
        usage: Arc<agent_usage::Broker>,
        deadline: Instant,
    ) -> Result<ReadyInstall> {
        if !cfg!(target_env = "gnu") {
            return Err(Failure::Unsupported);
        }
        let transfer = self.reserve(owner)?;
        let writer = self
            .native_writer
            .clone()
            .try_acquire_owned()
            .map_err(|_| agents::Failure::Busy)?;
        let authority = owner.clone();
        #[cfg(test)]
        let (before_claim, before_sync, fail_sync) = self.native_fixture.take(owner);
        self.wait_io(owner, None, deadline, IoMode::Durable, move |context| {
            let _permits = (transfer, writer);
            let project = match Project::capture_exact(
                context,
                &source,
                request.target.workspace_id,
                &request.target.expected_folder,
            ) {
                Ok(project) => project,
                Err(error) => return Ok(Err(agents::runtime(error).into())),
            };
            if received_in.is_some_and(|original| !original.same_instance(&project)) {
                return Ok(Err(agents::Failure::Changed.into()));
            }
            let mut denied = None;
            let accept = |claim: &mut dyn FnMut() -> sodashitsu_persist::Result<()>| {
                #[cfg(test)]
                if let Some(pause) = before_claim {
                    pause.block();
                }
                match import::gate(&project, &source, &authority, || Ok(claim())) {
                    Ok(claimed) => claimed,
                    Err(error) => {
                        denied = Some(error);
                        Err(PersistError::new(Kind::ConditionChanged, Stage::Commit))
                    }
                }
            };
            let applied = native::install(
                context,
                &project,
                &request,
                &usage.sources(),
                accept,
                || usage.invalidate_history(),
                #[cfg(test)]
                || {},
                #[cfg(test)]
                || {},
                #[cfg(test)]
                || {
                    if let Some(pause) = before_sync {
                        pause.block();
                    }
                    if fail_sync {
                        Err(PersistError::from_io(
                            std::io::Error::from_raw_os_error(5),
                            Stage::Commit,
                        ))
                    } else {
                        Ok(())
                    }
                },
            );
            if let Some(error) = denied {
                return Ok(Err(error));
            }
            let result = match applied {
                Ok(result) => result,
                Err(error) if error.effect == TargetEffect::None => match error.kind {
                    Kind::Io(ErrorKind::NotFound) => {
                        return Ok(Err(agents::Failure::NotFound.into()));
                    }
                    Kind::Symlink
                    | Kind::NotRegular
                    | Kind::NotDirectory
                    | Kind::WrongOwner
                    | Kind::Permissions => return Ok(Err(agents::Failure::Invalid.into())),
                    _ => return Err(error),
                },
                Err(error) => return Err(error),
            };
            Ok(Ok(ReadyInstall {
                project,
                request,
                result,
            }))
        })
        .await?
    }
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct Fixture {
    before_claim: Mutex<Option<tests::Pause>>,
    before_sync: Mutex<Option<tests::Pause>>,
    fail_sync: std::sync::atomic::AtomicBool,
    observer: Mutex<Option<tokio::sync::oneshot::Sender<WeakActor>>>,
}

#[cfg(test)]
impl Fixture {
    fn take(&self, owner: &Owner) -> (Option<tests::Pause>, Option<tests::Pause>, bool) {
        if let Some(observer) = self.observer.lock().unwrap().take() {
            let actor = owner.attachment().cloned().expect("isolated OpenSSH peer");
            let _ = observer.send(actor);
        }
        (
            self.before_claim.lock().unwrap().take(),
            self.before_sync.lock().unwrap().take(),
            self.fail_sync
                .swap(false, std::sync::atomic::Ordering::AcqRel),
        )
    }
}

#[cfg(test)]
impl Broker {
    pub(in crate::runtime) fn pause_install_for_test(
        &self,
        after_placement: bool,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let target = if after_placement {
            &self.native_fixture.before_sync
        } else {
            &self.native_fixture.before_claim
        };
        let (pause, entered, release) = tests::pause();
        assert!(target.lock().unwrap().replace(pause).is_none());
        (entered, release)
    }

    pub(in crate::runtime) fn fail_install_sync_for_test(&self) {
        self.native_fixture
            .fail_sync
            .store(true, std::sync::atomic::Ordering::Release);
    }

    pub(in crate::runtime) fn observe_install_peer_for_test(
        &self,
    ) -> tokio::sync::oneshot::Receiver<WeakActor> {
        let (send, receive) = tokio::sync::oneshot::channel();
        assert!(
            self.native_fixture
                .observer
                .lock()
                .unwrap()
                .replace(send)
                .is_none()
        );
        receive
    }
}
