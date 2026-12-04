use super::{
    CONTEXT_TTL, Command, Job, Output, PreparedContext,
    document::{Binding, Document},
    memory, scope_error, storage,
};
use crate::runtime::{Error, Result, lifecycle::Status as RuntimeStatus, panes::Source};
use sodashitsu_persist::{self as persist, Kind, Stage, file::ParentDir, operation::Context};
use sodashitsu_protocol::{
    agent_report::{ReportedEngine, State},
    work_binding::{Action, Intent, NormalAction, NormalScope, Status},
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
        let current =
            Self::capture_instance(context, &self.directory, self.exact).map_err(|error| {
                if error == Error::NotFound {
                    Error::Conflict
                } else {
                    error
                }
            })?;
        if current != self.instance {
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
    stale_reason: Option<&'static str>,
}

impl Completion {
    fn new(status: Status, project: Option<Project>) -> Self {
        Self {
            output: Output::Binding(status),
            project,
            stale_reason: None,
        }
    }

    pub(super) fn memory(reply: sodashitsu_protocol::work_memory::Reply, project: Project) -> Self {
        Self {
            output: Output::Memory(reply),
            project: Some(project),
            stale_reason: None,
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
    pub(super) fn publish<T>(
        &self,
        target: Option<(Uuid, u64)>,
        effect: impl FnOnce() -> T,
    ) -> Result<T> {
        let source = (self.scope.workspace_id, self.proof.workspace_epoch());
        self.broker.source.with_workspace_epochs(
            &[source, target.unwrap_or(source)],
            |document| {
                self.proof.check_snapshot(document).map_err(scope_error)?;
                let effect = || {
                    self.proof
                        .publish_under_snapshot(|| Ok(effect()))
                        .map_err(scope_error)
                };
                match &self.connection {
                    Some(connection) => connection.publish(effect)?,
                    None => self.caller.publish(effect)?,
                }
            },
        )?
    }
    pub(super) fn check_trigger(&self) -> Result<()> {
        if self.broker.clients.status() != RuntimeStatus::Running
            || self.disconnected.load(Ordering::Acquire)
        {
            return Err(Error::Closed);
        }
        self.caller.check()?;
        if let Some(connection) = &self.connection {
            self.caller
                .check_connection(connection)
                .map_err(|_| Error::NotFound)?;
        }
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
                self.proof
                    .check_live_report()
                    .map(|_| ())
                    .map_err(scope_error)
            })?
    }

    pub(super) fn check_reply(&self, completion: Completion) -> Result<Output> {
        self.check_trigger()?;
        self.live(completion.project.as_ref().map(Project::target))?;
        if let Some(action) = self.normal {
            let (status, context_id, project, expires_in_ms) = match completion.output {
                Output::Binding(status) => (status, None, None, None),
                Output::Prepared {
                    status,
                    context_id,
                    project,
                    expires,
                } => {
                    let remaining = expires
                        .saturating_duration_since(Instant::now())
                        .as_millis();
                    if remaining == 0 {
                        return Err(Error::NotFound);
                    }
                    (status, Some(context_id), project, Some(remaining as u64))
                }
                _ => return Err(Error::Internal),
            };
            return self
                .normal_reply(
                    action,
                    status,
                    context_id,
                    project.as_ref(),
                    expires_in_ms,
                    completion.stale_reason,
                )
                .map(Output::Normal);
        }
        Ok(completion.output)
    }

    fn normal_reply(
        &self,
        action: NormalAction,
        status: Status,
        context_id: Option<Uuid>,
        project: Option<&Project>,
        expires_in_ms: Option<u64>,
        stale_reason: Option<&str>,
    ) -> Result<String> {
        let (status_name, revision, target) = match status {
            Status::Unbound => ("unbound", None, None),
            Status::AwaitingReport { revision } => ("awaiting_report", Some(revision), None),
            Status::Ended { revision } => ("ended", Some(revision), None),
            Status::Stale { revision } => ("stale", Some(revision), None),
            Status::Bound {
                revision,
                target_workspace_id,
            } => ("bound", Some(revision), Some(target_workspace_id)),
        };
        let mut value = serde_json::json!({"version":1, "workspace_id":self.scope.workspace_id,
            "pane_id":self.scope.pane_id, "run_id":self.scope.run_id, "status":status_name, "revision":revision});
        let fields = value.as_object_mut().ok_or(Error::Internal)?;
        if let Some(target) = target {
            fields.insert("target_workspace_id".into(), serde_json::json!(target));
        }
        fields.insert(
            "connection_id".into(),
            serde_json::json!(self.connection.as_ref().map(|c| c.id())),
        );
        let (report, engine) = match self.proof.check_live_report().map_err(scope_error)? {
            State::Unreported => ("awaiting_report", None),
            State::Ended => ("ended", None),
            State::Reported {
                engine: ReportedEngine::Core(engine),
                ..
            } => ("reported", Some(engine.as_str())),
            State::Reported { .. } => ("unsupported", None),
        };
        fields.insert("report_state".into(), serde_json::json!(report));
        fields.insert("engine".into(), serde_json::json!(engine));
        if matches!(status, Status::Stale { .. }) {
            fields.insert(
                "stale_reason".into(),
                serde_json::json!(stale_reason.unwrap_or("source_changed")),
            );
        }
        let name = match action {
            NormalAction::Read => "read",
            NormalAction::Set { .. } => "set",
            NormalAction::Clear { .. } => "clear",
            NormalAction::Check {
                context_id,
                expected_revision,
            } => {
                if !matches!(status, Status::Bound { revision, .. } if revision == expected_revision)
                {
                    return Err(Error::Conflict);
                }
                fields.insert("context_id".into(), serde_json::json!(context_id));
                fields.insert("intent".into(), serde_json::json!("memory"));
                "check"
            }
            NormalAction::Prepare(intent) => {
                let (name, revision) = match intent {
                    Intent::Set {
                        expected_revision, ..
                    } => ("set", expected_revision),
                    Intent::Clear { expected_revision } => ("clear", Some(expected_revision)),
                    Intent::Memory { expected_revision } => ("memory", Some(expected_revision)),
                };
                fields.insert("intent".into(), serde_json::json!(name));
                fields.insert("expected_revision".into(), serde_json::json!(revision));
                fields.insert(
                    "context_id".into(),
                    serde_json::json!(context_id.ok_or(Error::Internal)?),
                );
                fields.insert(
                    "expires_in_ms".into(),
                    serde_json::json!(expires_in_ms.ok_or(Error::Internal)?),
                );
                if let Some(project) = project {
                    fields.insert("project".into(), serde_json::json!({"workspace_id":project.workspace,"path":project.as_str()}));
                }
                "prepare"
            }
        };
        fields.insert("action".into(), serde_json::json!(name));
        let output = serde_json::to_string(&value).map_err(|_| Error::Internal)?;
        let limit = if matches!(
            action,
            NormalAction::Prepare(Intent::Set { .. } | Intent::Memory { .. })
        ) {
            64 * 1024
        } else {
            1024
        };
        if output.len() > limit {
            return Err(Error::InvalidInput);
        }
        Ok(output)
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
        if let Some(project) = &self.prepared_project {
            if project.target().0 != workspace {
                return Err(Error::Conflict);
            }
            project.verify(context)?;
            return Ok(project.clone());
        }
        Project::capture(context, &self.broker.source, workspace, None)
    }

    fn inspect(&self, context: &Context, record: Option<&Binding>) -> Result<Completion> {
        let Some(record) = record else {
            return Ok(Completion::new(Status::Unbound, None));
        };
        let revision = record.revision;
        let mut stale_reason = None;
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
                        Ok(_) | Err(Error::Conflict) => {
                            stale_reason = Some("project_changed");
                        }
                        Err(Error::NotFound | Error::Unsupported) => {
                            stale_reason = Some("project_unavailable");
                        }
                        Err(error) => return Err(error),
                    }
                }
                Status::Stale { revision }
            }
        };
        let mut completion = Completion::new(status, None);
        completion.stale_reason = stale_reason;
        Ok(completion)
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
            Command::Prepare(intent) => {
                return Ok((|| {
                    let record = before
                        .as_ref()
                        .and_then(|disk| disk.document.0.get(&self.scope.pane_id));
                    let expected = match *intent {
                        Intent::Set {
                            expected_revision, ..
                        } => expected_revision,
                        Intent::Clear { expected_revision }
                        | Intent::Memory { expected_revision } => Some(expected_revision),
                    };
                    if record.map(|value| value.revision) != expected {
                        return Err(Error::Conflict);
                    }
                    let current = self.inspect(context, record)?;
                    let project = match *intent {
                        Intent::Set {
                            target_workspace_id,
                            ..
                        } => {
                            if !matches!(
                                self.proof.check_report().map_err(scope_error)?,
                                State::Reported {
                                    engine: ReportedEngine::Core(_),
                                    ..
                                }
                            ) {
                                return Err(Error::Conflict);
                            }
                            Some(self.project(context, target_workspace_id)?)
                        }
                        Intent::Memory { .. } => {
                            Some(current.project.clone().ok_or(Error::Conflict)?)
                        }
                        Intent::Clear { .. } => None,
                    };
                    self.check_project(context, project.as_ref())?;
                    if project.as_ref().is_some_and(|p| {
                        !p.as_str().starts_with('/') || p.as_str().chars().any(char::is_control)
                    }) {
                        return Err(Error::InvalidInput);
                    }
                    let Output::Binding(status) = current.output else {
                        return Err(Error::Internal);
                    };
                    if let Some(action) = self.normal {
                        self.normal_reply(
                            action,
                            status,
                            Some(Uuid::from_u128(1)),
                            project.as_ref(),
                            Some(300_000),
                            current.stale_reason,
                        )?;
                    }
                    let prepared = PreparedContext {
                        owner: self.caller.clone(),
                        connection: self.connection.clone(),
                        scope: NormalScope {
                            scope: self.scope,
                            connection_id: self.connection.as_ref().map(|c| c.id()),
                        },
                        proof: self.proof.clone(),
                        intent: *intent,
                        project: project.clone(),
                        expires: Instant::now() + CONTEXT_TTL,
                    };
                    let expires = prepared.expires;
                    let context_id = self.broker.insert_context(prepared)?;
                    #[cfg(test)]
                    self.broker.pause(&self.broker.after_commit);
                    Ok(Completion {
                        output: Output::Prepared {
                            status,
                            context_id,
                            project: project.clone(),
                            expires,
                        },
                        project,
                        stale_reason: current.stale_reason,
                    })
                })());
            }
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
        let rejected = std::cell::Cell::new(None);
        let result = storage::write(
            context,
            &parent,
            before.as_ref(),
            &document,
            || {
                #[cfg(test)]
                self.broker.pause(&self.broker.before_commit);
                if let Err(error) = self.check_project(context, completion.project.as_ref()) {
                    rejected.set(Some(error));
                    return Err(persist::Error::new(Kind::ConditionChanged, Stage::Commit));
                }
                Ok(())
            },
            |rename| {
                #[cfg(test)]
                self.broker.pause(&self.broker.before_publication);
                self.publish(completion.project.as_ref().map(Project::target), rename)
                    .map_err(|error| {
                        rejected.set(Some(error));
                        persist::Error::new(Kind::ConditionChanged, Stage::Commit)
                    })?
            },
        );
        if let Some(error) = rejected.get() {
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
