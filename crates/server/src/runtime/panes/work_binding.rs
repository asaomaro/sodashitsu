//! Private authority from the pane Hub for work on a current conversation.
use super::owner::BindingRun;
use crate::runtime::agents::{Failure, Result, Target};
use crate::runtime::lifecycle::{ConnectionGrant, RunSendGate};
use crate::runtime::pane_invocation::ReportOrigin;
use sodashitsu_protocol::agent_report::State;
use sodashitsu_pty::ObservationProbe;
use std::sync::{Arc, Weak};

#[derive(Clone)]
pub(in crate::runtime) struct BindingScope {
    target: Target,
    run: BindingRun,
    generation: Weak<RunSendGate>,
    report_revision: uuid::Uuid,
    report: State,
    report_origin: Option<(Arc<ReportOrigin>, ObservationProbe)>,
    directory_probe: ObservationProbe,
    cursor_usage: Option<sodashitsu_protocol::agent_usage::CursorUsage>,
    cursor_numeric_gate: Option<Weak<RunSendGate>>,
}

impl BindingScope {
    /// Preserve the exact bound run and workspace while discarding the
    /// delivery proof deadline. Callers must supply fresh input authorization.
    #[cfg(target_os = "linux")]
    pub(super) fn retain_graph_selection(&self) -> Result<Self> {
        let mut retained = self.clone();
        retained.target = self.target.retain_graph_selection()?;
        Ok(retained)
    }
    /// Internal auto-summary only: Source -> run -> report -> settings -> job.
    pub(in crate::runtime) fn publish_auto<T>(
        &self,
        settings: &crate::runtime::agent_summary::settings::SummarySettingsStore,
        revision: uuid::Uuid,
        live: &RunSendGate,
        effect: impl FnOnce() -> T,
    ) -> Result<T> {
        self.target.with_current(|| {
            self.publish_under_snapshot(|| {
                settings
                    .publish_revision(Some(revision), || {
                        let _live = live.lock_open().ok_or(Failure::Cancelled)?;
                        Ok(effect())
                    })
                    .map_err(crate::runtime::agents::runtime)?
            })
        })
    }
    /// The caller already holds the Source and session/connection guards.
    /// Do not call Target or reacquire Source inside this closure.
    pub(in crate::runtime) fn publish_under_snapshot<T>(
        &self,
        effect: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let generation = self.generation.upgrade().ok_or(Failure::Changed)?;
        let _run = self.run.lock_current().ok_or(Failure::Changed)?;
        generation.while_open(effect).ok_or(Failure::Changed)?
    }
    pub(in crate::runtime) fn detach_notice_job(&self) -> Self {
        let mut scope = self.clone();
        scope.target = self.target.detach_notice_job();
        scope
    }
    pub(in crate::runtime) async fn notice_workspace_ended(&self) {
        self.target.notice_workspace_ended().await;
    }

    pub(in crate::runtime) async fn notice_actor(
        &self,
        id: uuid::Uuid,
        kind: sodashitsu_agent_observation::Kind,
    ) -> Option<(super::PinnedActor, Arc<RunSendGate>)> {
        self.run.notice_actor(id, kind).await
    }

    pub(in crate::runtime) fn publish_notice_job<T>(
        &self,
        effect: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.target.with_current(|| {
            let generation = self.generation.upgrade().ok_or(Failure::Changed)?;
            let _run = self.run.lock_current().ok_or(Failure::Changed)?;
            generation.while_open(effect).ok_or(Failure::Changed)?
        })
    }
    pub(super) fn new(
        target: Target,
        run: BindingRun,
        generation: Weak<RunSendGate>,
        report_revision: uuid::Uuid,
        report: State,
        report_origin: Option<(Arc<ReportOrigin>, ObservationProbe)>,
        directory_probe: ObservationProbe,
    ) -> Self {
        Self {
            target,
            run,
            generation,
            report_revision,
            report,
            report_origin,
            directory_probe,
            cursor_usage: None,
            cursor_numeric_gate: None,
        }
    }

    pub(super) fn with_cursor_usage(
        mut self,
        value: Option<sodashitsu_protocol::agent_usage::CursorUsage>,
        gate: &Arc<RunSendGate>,
    ) -> Self {
        if value.as_ref().is_some_and(|v| v.tokens.is_some()) {
            self.cursor_numeric_gate = Some(Arc::downgrade(gate));
        }
        self.cursor_usage = value;
        self
    }
    pub(in crate::runtime) fn has_cursor_numbers(&self) -> bool {
        self.cursor_numeric_gate.is_some()
    }
    pub(in crate::runtime) fn cursor_usage(
        &self,
    ) -> Option<sodashitsu_protocol::agent_usage::CursorUsage> {
        self.cursor_usage.clone()
    }
    pub(in crate::runtime) fn publish_usage_http<T>(
        &self,
        effect: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.target.with_current(|| {
            self.check_provider_origin()?;
            let generation = self.generation.upgrade().ok_or(Failure::Changed)?;
            let _run = self.run.lock_current().ok_or(Failure::Changed)?;
            generation
                .while_open(|| self.publish_usage(effect))
                .ok_or(Failure::Changed)?
        })
    }
    pub(in crate::runtime) fn publish_usage<T>(
        &self,
        effect: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        if let Some(gate) = &self.cursor_numeric_gate {
            let gate = gate.upgrade().ok_or(Failure::Changed)?;
            gate.while_open(effect).ok_or(Failure::Changed)?
        } else {
            effect()
        }
    }
    pub(in crate::runtime) fn directory_probe(&self) -> ObservationProbe {
        self.directory_probe.clone()
    }

    pub(in crate::runtime) fn check_run(&self) -> Result<()> {
        self.target.with_current(|| self.check_live_run())
    }

    #[cfg(test)]
    pub(super) fn take_fork_receipt_omission(&self) -> bool {
        self.run.take_fork_receipt_omission()
    }

    pub(in crate::runtime) fn publish_run<T>(
        &self,
        connection: &ConnectionGrant,
        actor: Option<&crate::runtime::bridge::realm::WeakActor>,
        effect: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.target.with_current(|| {
            connection
                .publish_with_attachment(actor, || {
                    let _run = self.run.lock_current().ok_or(Failure::Changed)?;
                    effect()
                })
                .map_err(crate::runtime::agents::runtime)?
        })
    }

    pub(super) fn publish_preview_pair<T>(
        &self,
        first: &super::preview::PreviewConnection,
        second: &super::preview::PreviewConnection,
        effect: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.publish_preview_owners([first, second], effect)
    }

    pub(super) fn publish_preview_owners<const N: usize, T>(
        &self,
        owners: [&super::preview::PreviewConnection; N],
        effect: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let grants = owners.map(|owner| (&owner.grant, owner.actor.as_ref()));
        self.publish_preview_grants(&grants, effect)
    }

    pub(super) fn publish_preview_group<T>(
        &self,
        owners: &[&super::preview::PreviewConnection],
        effect: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let grants: Vec<_> = owners
            .iter()
            .map(|owner| (&owner.grant, owner.actor.as_ref()))
            .collect();
        self.publish_preview_grants(&grants, effect)
    }

    fn publish_preview_grants<T>(
        &self,
        grants: &[(
            &ConnectionGrant,
            Option<&crate::runtime::bridge::realm::WeakActor>,
        )],
        effect: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.target.with_preview_snapshot(|| {
            ConnectionGrant::publish_preview_owners(grants, || {
                let _run = self.run.lock_current().ok_or(Failure::Changed)?;
                effect()
            })
            .map_err(crate::runtime::agents::runtime)?
        })
    }

    pub(in crate::runtime) fn check_report(&self) -> Result<&State> {
        self.target.with_current(|| self.check_live_report())
    }

    pub(in crate::runtime) fn session_tools_source(
        &self,
    ) -> Result<Option<sodashitsu_protocol::session_tools::ReportRef>> {
        Ok(match self.check_report()? {
            State::Reported {
                engine, session, ..
            } => Some(sodashitsu_protocol::session_tools::ReportRef {
                kind: engine.as_str().to_owned(),
                session_id: session.as_str().to_owned(),
                report_revision: self.report_revision,
            }),
            _ => None,
        })
    }

    pub(in crate::runtime) fn matches_reported_foreground(&self) -> bool {
        self.report_origin
            .as_ref()
            .is_some_and(|(origin, probe)| origin.is_foreground(probe))
    }

    pub(in crate::runtime) fn reported_origin(&self) -> Option<Arc<ReportOrigin>> {
        self.report_origin
            .as_ref()
            .and_then(|(origin, probe)| origin.is_foreground(probe).then(|| origin.clone()))
    }

    pub(in crate::runtime) fn has_report_origin(&self) -> bool {
        self.report_origin.is_some()
    }

    pub(in crate::runtime) fn matches_reported_actor(&self, actor: &super::PinnedActor) -> bool {
        self.reported_origin()
            .is_some_and(|origin| actor.current() && origin.matches_image(&actor.image))
    }

    pub(in crate::runtime) async fn run_ended(&self) {
        self.run.ended().await;
    }

    pub(in crate::runtime) async fn report_ended(&self) {
        let Some(generation) = self.generation.upgrade() else {
            return;
        };
        let requires_origin = matches!(
            &self.report,
            State::Reported {
                engine: sodashitsu_protocol::agent_report::ReportedEngine::Agy
                    | sodashitsu_protocol::agent_report::ReportedEngine::Muse
                    | sodashitsu_protocol::agent_report::ReportedEngine::Grok
                    | sodashitsu_protocol::agent_report::ReportedEngine::Cursor,
                ..
            }
        );
        tokio::select! {
            _ = self.run.ended() => {},
            _ = generation.ended() => {},
            _ = async {
                if !requires_origin { return std::future::pending::<()>().await; }
                loop {
                    match self.report_origin.as_ref() {
                        Some((origin, probe)) => match origin.report_foreground_status(probe) {
                            Ok(false) => return,
                            Ok(true) | Err(_) => {},
                        },
                        None => return,
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                }
            } => {},
        }
    }

    pub(in crate::runtime) fn publish_report<T>(
        &self,
        connection: &ConnectionGrant,
        actor: Option<&crate::runtime::bridge::realm::WeakActor>,
        send: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.target.with_current(|| {
            connection
                .publish_with_attachment(actor, || {
                    self.check_provider_origin()?;
                    let generation = self.generation.upgrade().ok_or(Failure::Changed)?;
                    let _run = self.run.lock_current().ok_or(Failure::Changed)?;
                    generation.while_open(send).ok_or(Failure::Changed)?
                })
                .map_err(crate::runtime::agents::runtime)?
        })
    }

    /// The checked prompt's source document and report stay locked until effect returns.
    pub(in crate::runtime) fn publish_prompt_checked<T>(
        &self,
        connection: &ConnectionGrant,
        workspace: uuid::Uuid,
        pane: uuid::Uuid,
        tab: uuid::Uuid,
        project: &str,
        send: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.target.with_prompt_document(|document| {
            if !prompt_document_matches(document, workspace, pane, tab, project) {
                return Err(Failure::Changed);
            }
            connection
                .publish_with_attachment(None, || {
                    let generation = self.generation.upgrade().ok_or(Failure::Changed)?;
                    let _run = self.run.lock_current().ok_or(Failure::Changed)?;
                    generation.while_open(send).ok_or(Failure::Changed)?
                })
                .map_err(crate::runtime::agents::runtime)?
        })
    }

    /// Continue accepted work using its authenticated session, independent of
    /// the original socket lease. Lock order matches `publish_report`.
    pub(in crate::runtime) fn publish_report_for_session<T>(
        &self,
        auth: &crate::auth::AuthService,
        verifier: &crate::auth::Verifier,
        send: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.target.with_current(|| {
            auth.with_current_session_owner(verifier, || {
                self.check_provider_origin()?;
                let generation = self.generation.upgrade().ok_or(Failure::Changed)?;
                let _run = self.run.lock_current().ok_or(Failure::Changed)?;
                generation.while_open(send).ok_or(Failure::Changed)?
            })
            .ok_or(Failure::Unauthorized)?
        })
    }

    pub(in crate::runtime) fn is_for(
        &self,
        context: &Arc<crate::runtime::agents::Context>,
    ) -> bool {
        self.target.is_for(context)
    }

    pub(in crate::runtime) fn publish_report_to_run<T>(
        &self,
        connection: &ConnectionGrant,
        attachment: Option<&crate::runtime::bridge::realm::WeakActor>,
        child_id: uuid::Uuid,
        child: &BindingRun,
        send: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.target.with_current(|| {
            connection
                .publish_with_attachment(attachment, || {
                    let source_id = self.target.request().run_id();
                    if source_id == child_id {
                        return Err(Failure::Changed);
                    }
                    let (first, second) = if source_id < child_id {
                        (&self.run, child)
                    } else {
                        (child, &self.run)
                    };
                    let generation = self.generation.upgrade().ok_or(Failure::Changed)?;
                    let _first = first.lock_current().ok_or(Failure::Changed)?;
                    let _second = second.lock_current().ok_or(Failure::Changed)?;
                    generation.while_open(send).ok_or(Failure::Changed)?
                })
                .map_err(crate::runtime::agents::runtime)?
        })
    }

    /// Call only while checking the actual session and current Source elsewhere.
    pub(in crate::runtime) fn check_live_run(&self) -> Result<()> {
        if self.run.is_current() {
            Ok(())
        } else {
            Err(Failure::Changed)
        }
    }

    pub(in crate::runtime) fn check_live_report(&self) -> Result<&State> {
        self.check_live_run()?;
        self.check_provider_origin()?;
        if self
            .generation
            .upgrade()
            .is_none_or(|generation| generation.while_open(|| ()).is_none())
        {
            return Err(Failure::Changed);
        }
        Ok(&self.report)
    }

    fn check_provider_origin(&self) -> Result<()> {
        if matches!(
            &self.report,
            State::Reported {
                engine: sodashitsu_protocol::agent_report::ReportedEngine::Agy
                    | sodashitsu_protocol::agent_report::ReportedEngine::Muse
                    | sodashitsu_protocol::agent_report::ReportedEngine::Grok
                    | sodashitsu_protocol::agent_report::ReportedEngine::Cursor,
                ..
            }
        ) && !self
            .report_origin
            .as_ref()
            .is_some_and(|(origin, probe)| origin.report_is_foreground(probe))
        {
            return Err(Failure::Changed);
        }
        Ok(())
    }

    pub(in crate::runtime) fn workspace_epoch(&self) -> u64 {
        self.target.workspace_epoch()
    }

    pub(in crate::runtime) fn observation_request(&self) -> sodashitsu_agent_observation::Request {
        self.target.request()
    }

    pub(in crate::runtime) fn report_revision(&self) -> uuid::Uuid {
        self.report_revision
    }

    pub(super) fn run(&self) -> &BindingRun {
        &self.run
    }

    #[cfg(test)]
    pub(in crate::runtime) fn run_for_test(&self) -> BindingRun {
        self.run.clone()
    }

    pub(in crate::runtime) fn check_snapshot(
        &self,
        document: &sodashitsu_domain::SessionDocument,
    ) -> Result<()> {
        self.target.check_snapshot(document)
    }
}

#[cfg(target_os = "linux")]
fn prompt_document_matches(
    document: &sodashitsu_domain::SessionDocument,
    workspace: uuid::Uuid,
    pane: uuid::Uuid,
    tab: uuid::Uuid,
    project: &str,
) -> bool {
    document
        .snapshot()
        .workspaces
        .iter()
        .find(|w| w.id == workspace)
        .is_some_and(|w| {
            w.project_dir.as_deref() == Some(project)
                && w.tabs
                    .iter()
                    .any(|t| t.id == tab && t.panes.iter().any(|p| p.id == pane))
        })
}

#[cfg(all(test, target_os = "linux"))]
mod checked_prompt_tests {
    use super::prompt_document_matches;
    use sodashitsu_domain::{SessionDocument, Snapshot, Workspace};
    #[test]
    fn project_and_pane_tab_are_exact() {
        let mut workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        workspace.project_dir = Some("/tmp/project".into());
        let id = workspace.id;
        let tab = workspace.tabs[0].id;
        let pane = workspace.tabs[0].panes[0].id;
        let document = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            groups: vec![],
            focus: None,
        })
        .unwrap();
        assert!(prompt_document_matches(
            &document,
            id,
            pane,
            tab,
            "/tmp/project"
        ));
        assert!(!prompt_document_matches(
            &document,
            id,
            pane,
            tab,
            "/tmp/other"
        ));
        assert!(!prompt_document_matches(
            &document,
            id,
            pane,
            uuid::Uuid::from_u128(99),
            "/tmp/project"
        ));
        assert!(!prompt_document_matches(
            &document,
            id,
            uuid::Uuid::from_u128(98),
            tab,
            "/tmp/project"
        ));
    }
}

// Publish bounded report evidence under the exact current run and report gates.
pub(in crate::runtime) struct UsageReportAuthority {
    source: super::Source,
    connection: ConnectionGrant,
    scopes: Vec<BindingScope>,
    numeric_scopes: Vec<BindingScope>,
    epochs: Vec<(uuid::Uuid, u64)>,
    live: Arc<RunSendGate>,
}
impl UsageReportAuthority {
    pub(in crate::runtime) fn new(
        source: super::Source,
        connection: ConnectionGrant,
        mut scopes: Vec<BindingScope>,
        numeric_scopes: Vec<BindingScope>,
        live: Arc<RunSendGate>,
    ) -> Result<Self> {
        if scopes.len() > 12 || numeric_scopes.len() > 64 {
            return Err(Failure::Invalid);
        }
        scopes.sort_by_key(|s| s.observation_request().run_id());
        let mut unique: Vec<BindingScope> = Vec::new();
        for scope in scopes {
            let request = scope.observation_request();
            if let Some(old) = unique
                .last()
                .filter(|old| old.observation_request().run_id() == request.run_id())
            {
                if old.observation_request() != request
                    || old.report_revision != scope.report_revision
                    || !Arc::ptr_eq(&old.run.send_gate, &scope.run.send_gate)
                    || !old.generation.ptr_eq(&scope.generation)
                {
                    return Err(Failure::Changed);
                }
                continue;
            }
            unique.push(scope);
        }
        let mut epochs = std::collections::BTreeMap::new();
        for scope in unique.iter().chain(numeric_scopes.iter()) {
            let id = scope.observation_request().workspace_id();
            let epoch = scope.workspace_epoch();
            if epochs
                .insert(id, epoch)
                .is_some_and(|previous| previous != epoch)
            {
                return Err(Failure::Changed);
            }
        }
        Ok(Self {
            source,
            connection,
            scopes: unique,
            numeric_scopes,
            epochs: epochs.into_iter().collect(),
            live,
        })
    }
    pub(in crate::runtime) fn publish<T>(&self, effect: impl FnOnce() -> Result<T>) -> Result<T> {
        self.source
            .with_workspace_epochs(&self.epochs, |document| {
                for scope in self.scopes.iter().chain(self.numeric_scopes.iter()) {
                    scope.check_snapshot(document)?;
                }
                self.connection
                    .publish(|| {
                        for scope in &self.numeric_scopes {
                            scope.check_provider_origin()?;
                        }
                        let generations: Vec<_> = self
                            .scopes
                            .iter()
                            .map(|s| s.generation.upgrade().ok_or(Failure::Changed))
                            .collect::<Result<_>>()?;
                        let mut runs = Vec::with_capacity(self.scopes.len());
                        for scope in &self.scopes {
                            runs.push(scope.run.lock_current().ok_or(Failure::Changed)?);
                        }
                        let mut guards = Vec::with_capacity(generations.len());
                        for generation in &generations {
                            guards.push(generation.lock_open().ok_or(Failure::Changed)?);
                        }
                        let mut numeric = self
                            .numeric_scopes
                            .iter()
                            .map(|scope| {
                                scope
                                    .cursor_numeric_gate
                                    .as_ref()
                                    .ok_or(Failure::Changed)?
                                    .upgrade()
                                    .ok_or(Failure::Changed)
                            })
                            .collect::<Result<Vec<_>>>()?;
                        numeric.sort_by_key(|gate| Arc::as_ptr(gate) as usize);
                        numeric.dedup_by(|a, b| Arc::ptr_eq(a, b));
                        let mut numeric_guards = Vec::with_capacity(numeric.len());
                        for gate in &numeric {
                            numeric_guards.push(gate.lock_open().ok_or(Failure::Changed)?);
                        }
                        let _live = self.live.lock_open().ok_or(Failure::Cancelled)?;
                        effect()
                    })
                    .map_err(crate::runtime::agents::runtime)?
            })
            .map_err(crate::runtime::agents::runtime)?
    }
    pub(in crate::runtime) async fn ended(&self) {
        let Ok(mut cancelled) = self.connection.cancellation() else {
            return;
        };
        let reports = async {
            let waits = self
                .scopes
                .iter()
                .chain(self.numeric_scopes.iter())
                .map(|scope| {
                    Box::pin(async move {
                        tokio::select! {
                            _ = scope.report_ended() => {},
                            _ = scope.notice_workspace_ended() => {},
                            _ = async {
                                if let Some(gate) = scope.cursor_numeric_gate.as_ref() {
                                    match gate.upgrade() {
                                        Some(gate) => gate.ended().await,
                                        None => {},
                                    }
                                } else { std::future::pending::<()>().await; }
                            } => {},
                        }
                    })
                })
                .collect::<Vec<_>>();
            if waits.is_empty() {
                std::future::pending::<()>().await;
            } else {
                let _ = futures_util::future::select_all(waits).await;
            }
        };
        tokio::select! {_=self.live.ended()=>{},_=cancelled.wait_for(|v|*v)=>{},_=reports=>{}}
    }
}
