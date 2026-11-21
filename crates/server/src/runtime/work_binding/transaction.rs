use super::{
    Command, Job, Output,
    document::{Binding, Document},
    memory, scope_error, storage,
};
use crate::runtime::{Error, Result, lifecycle::Status as RuntimeStatus, panes::Source};
use sodashitsu_persist::{self as persist, Kind, Stage, file::ParentDir, operation::Context};
use sodashitsu_protocol::{
    agent_report::{ReportedEngine, State},
    work_binding::{Action, Status},
};
use sodashitsu_workspace_files::{self as files, ProjectDirectory, ProjectInstance};
use std::{path::Path, sync::atomic::Ordering, time::Instant};
use uuid::Uuid;

#[derive(Clone)]
pub(in crate::runtime) struct Project {
    workspace: Uuid,
    epoch: u64,
    directory: ProjectDirectory,
    instance: ProjectInstance,
    exact: bool,
}

impl Project {
    pub(in crate::runtime) fn capture(
        context: &Context,
        source: &Source,
        workspace: Uuid,
        expected: Option<&str>,
    ) -> Result<Self> {
        Self::capture_with(context, source, workspace, expected, false)
    }

    pub(in crate::runtime) fn capture_exact(
        context: &Context,
        source: &Source,
        workspace: Uuid,
        expected: &str,
    ) -> Result<Self> {
        Self::capture_with(context, source, workspace, Some(expected), true)
    }

    fn capture_with(
        context: &Context,
        source: &Source,
        workspace: Uuid,
        expected: Option<&str>,
        exact: bool,
    ) -> Result<Self> {
        let (document, epoch) = source.workspace_version(workspace)?;
        let configured = document
            .snapshot()
            .workspaces
            .iter()
            .find(|value| value.id == workspace)
            .and_then(|value| value.project_dir.as_deref())
            .ok_or(Error::NotFound)?;
        if expected.is_some_and(|expected| expected != configured) {
            return Err(Error::Conflict);
        }
        let directory = ProjectDirectory::parse(configured).map_err(|_| Error::Conflict)?;
        let instance = Self::capture_instance(context, &directory, exact)?;
        Ok(Self {
            workspace,
            epoch,
            directory,
            instance,
            exact,
        })
    }

    pub(in crate::runtime) fn as_str(&self) -> &str {
        self.directory.as_str()
    }

    fn capture_instance(
        context: &Context,
        directory: &ProjectDirectory,
        exact: bool,
    ) -> Result<ProjectInstance> {
        Self::open(context, directory, exact)
            .and_then(|parent| files::pinned_project_instance(context, &parent))
            .map_err(|error| match error {
                files::Error::NotFound | files::Error::Changed | files::Error::Stale => {
                    Error::NotFound
                }
                files::Error::Invalid => Error::Conflict,
                files::Error::Unsupported => Error::Unsupported,
                files::Error::Cancelled | files::Error::TimedOut => Error::Unavailable,
                _ => Error::Persistence,
            })
    }

    fn open<'a>(
        context: &'a Context,
        directory: &ProjectDirectory,
        exact: bool,
    ) -> files::Result<ParentDir<'a>> {
        let path = Path::new(directory.as_str());
        if exact {
            files::open_project_exact(context, path)
        } else {
            files::open_project(context, path)
        }
    }

    pub(in crate::runtime) fn verify(&self, context: &Context) -> Result<()> {
        if Self::capture_instance(context, &self.directory, self.exact)? != self.instance {
            return Err(Error::Conflict);
        }
        Ok(())
    }

    pub(in crate::runtime) fn pin<'a>(&self, context: &'a Context) -> Result<ParentDir<'a>> {
        let dir = Self::open(context, &self.directory, self.exact).map_err(|_| Error::Conflict)?;
        let handle = dir.stable_handle(context).map_err(memory::io_error)?;
        if dir.identity() != self.instance.stat || handle != self.instance.handle {
            return Err(Error::Conflict);
        }
        Ok(dir)
    }

    pub(in crate::runtime) fn target(&self) -> (Uuid, u64) {
        (self.workspace, self.epoch)
    }

    pub(in crate::runtime) fn same_instance(&self, other: &Self) -> bool {
        self.target() == other.target()
            && self.as_str() == other.as_str()
            && self.instance == other.instance
    }
}

pub(super) struct Completion {
    output: Output,
    project: Option<Project>,
}

impl Completion {
    fn new(status: Status, project: Option<Project>) -> Self {
        Self {
            output: Output::Binding(status),
            project,
        }
    }

    pub(super) fn memory(reply: sodashitsu_protocol::work_memory::Reply, project: Project) -> Self {
        Self {
            output: Output::Memory(reply),
            project: Some(project),
        }
    }
}

enum Plan {
    Inspect(Completion),
    Write {
        completion: Completion,
        document: Document,
    },
}

impl Job {
    pub(super) fn check_trigger(&self) -> Result<()> {
        if self.broker.clients.status() != RuntimeStatus::Running
            || self.disconnected.load(Ordering::Acquire)
        {
            return Err(Error::Closed);
        }
        self.caller.check()?;
        if Instant::now() >= self.deadline {
            return Err(Error::Unavailable);
        }
        Ok(())
    }

    // Physical directory/file checks happen outside the Source guard.
    fn live(&self, target: Option<(Uuid, u64)>) -> Result<()> {
        let source = (self.scope.workspace_id, self.proof.workspace_epoch());
        let epochs = [source, target.unwrap_or(source)];
        self.broker
            .source
            .with_workspace_epochs(&epochs, |document| {
                self.caller.check()?;
                self.proof.check_snapshot(document).map_err(scope_error)?;
                match self.command {
                    Command::Binding(Action::Clear { .. }) => self.proof.check_live_run(),
                    _ => self.proof.check_live_report().map(|_| ()),
                }
                .map_err(scope_error)
            })?
    }

    pub(super) fn check_reply(&self, completion: Completion) -> Result<Output> {
        self.check_trigger()?;
        self.live(completion.project.as_ref().map(Project::target))?;
        Ok(completion.output)
    }

    pub(super) fn check_project(&self, context: &Context, project: Option<&Project>) -> Result<()> {
        self.check_trigger()?;
        if let Some(project) = project {
            project.verify(context)?;
        }
        self.check_trigger()?;
        self.live(project.map(Project::target))
    }

    fn project(&self, context: &Context, workspace: Uuid) -> Result<Project> {
        Project::capture(context, &self.broker.source, workspace, None)
    }

    fn inspect(&self, context: &Context, record: Option<&Binding>) -> Result<Completion> {
        let Some(record) = record else {
            return Ok(Completion::new(Status::Unbound, None));
        };
        let revision = record.revision;
        let status = match self.proof.check_report().map_err(scope_error)? {
            State::Unreported => Status::AwaitingReport { revision },
            State::Ended => Status::Ended { revision },
            State::Reported {
                engine, session, ..
            } => {
                if record.workspace == self.scope.workspace_id
                    && ReportedEngine::from(record.engine) == *engine
                    && record.session == *session
                {
                    match self.project(context, record.target) {
                        Ok(project)
                            if project.directory == record.project
                                && project.instance == record.instance =>
                        {
                            return Ok(Completion::new(
                                Status::Bound {
                                    revision,
                                    target_workspace_id: record.target,
                                },
                                Some(project),
                            ));
                        }
                        Ok(_) | Err(Error::NotFound | Error::Conflict | Error::Unsupported) => {}
                        Err(error) => return Err(error),
                    }
                }
                Status::Stale { revision }
            }
        };
        Ok(Completion::new(status, None))
    }

    pub(super) fn memory_project(
        &self,
        context: &Context,
        disk: Option<&storage::Disk>,
        revision: Uuid,
    ) -> Result<Project> {
        self.check_trigger()?;
        self.live(None)?;
        let record = disk
            .and_then(|disk| disk.document.0.get(&self.scope.pane_id))
            .filter(|record| record.revision == revision)
            .ok_or(Error::Conflict)?;
        let completion = self.inspect(context, Some(record))?;
        self.check_project(context, completion.project.as_ref())?;
        completion.project.ok_or(Error::Conflict)
    }

    fn plan(
        &self,
        context: &Context,
        disk: Option<&storage::Disk>,
        action: Action,
    ) -> Result<Plan> {
        let pane = self.scope.pane_id;
        let record = disk.and_then(|disk| disk.document.0.get(&pane));
        let (completion, binding) = match action {
            Action::Read => return self.inspect(context, record).map(Plan::Inspect),
            Action::Clear { expected_revision } => {
                if record.map(|record| record.revision) != Some(expected_revision) {
                    return Err(Error::Conflict);
                }
                (Completion::new(Status::Unbound, None), None)
            }
            Action::Set {
                target_workspace_id,
                expected_revision,
            } => {
                if record.map(|record| record.revision) != expected_revision {
                    return Err(Error::Conflict);
                }
                let State::Reported {
                    engine: ReportedEngine::Core(engine),
                    session,
                    ..
                } = self.proof.check_report().map_err(scope_error)?
                else {
                    return Err(Error::Conflict);
                };
                let project = self.project(context, target_workspace_id)?;
                let revision = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
                if disk.is_some_and(|disk| {
                    disk.document
                        .0
                        .values()
                        .any(|record| record.revision == revision)
                }) {
                    return Err(Error::Internal);
                }
                let binding = Binding {
                    workspace: self.scope.workspace_id,
                    revision,
                    engine: *engine,
                    session: session.clone(),
                    target: target_workspace_id,
                    project: project.directory.clone(),
                    instance: project.instance.clone(),
                };
                (
                    Completion::new(
                        Status::Bound {
                            revision,
                            target_workspace_id,
                        },
                        Some(project),
                    ),
                    Some(binding),
                )
            }
        };
        let mut document = disk.map(|disk| disk.document.clone()).unwrap_or_default();
        let current = self.broker.source.current()?;
        document.0.retain(|id, _| {
            current.snapshot().workspaces.iter().any(|workspace| {
                workspace
                    .tabs
                    .iter()
                    .any(|tab| tab.panes.iter().any(|pane| pane.id == *id))
            })
        });
        if let Some(binding) = binding {
            document.0.insert(pane, binding);
        } else {
            document.0.remove(&pane);
        }
        Ok(Plan::Write {
            completion,
            document,
        })
    }

    pub(super) fn perform(&self, context: &Context) -> persist::Result<Result<Completion>> {
        let before_read = self.check_trigger().and_then(|()| self.live(None));
        if let Err(error) = before_read {
            return Ok(Err(error));
        }
        let parent = storage::parent(&self.broker.files, context)?;
        let before = storage::read(context, &parent)?;
        let action = match &self.command {
            Command::Binding(action) => *action,
            Command::Memory { revision, action } => {
                return Ok(memory::perform(
                    self,
                    context,
                    &parent,
                    before.as_ref(),
                    *revision,
                    action,
                ));
            }
        };
        let (completion, document) = match self.plan(context, before.as_ref(), action) {
            Ok(Plan::Inspect(completion)) => {
                return Ok(self
                    .check_project(context, completion.project.as_ref())
                    .map(|()| completion));
            }
            Ok(Plan::Write {
                completion,
                document,
            }) => (completion, document),
            Err(error) => return Ok(Err(error)),
        };
        let mut rejected = None;
        let result = storage::write(context, &parent, before.as_ref(), &document, || {
            #[cfg(test)]
            self.broker.pause(&self.broker.before_commit);
            if let Err(error) = self.check_project(context, completion.project.as_ref()) {
                rejected = Some(error);
                return Err(persist::Error::new(Kind::ConditionChanged, Stage::Commit));
            }
            Ok(())
        });
        if let Some(error) = rejected {
            return Ok(Err(error));
        }
        result?;
        #[cfg(test)]
        self.broker.pause(&self.broker.after_commit);
        Ok(self
            .check_project(context, completion.project.as_ref())
            .map(|()| completion))
    }
}
