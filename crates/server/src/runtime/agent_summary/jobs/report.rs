//! Dedicated report reservation and fresh execution on the shared process pool.
use super::*;
use crate::auth::Secret;
use crate::runtime::panes::UsageReportAuthority;
use sodashitsu_protocol::agent_usage_analysis::{self as wire, Document, Metrics, Reply};
use std::time::Instant;

pub(in crate::runtime) struct ReportJob {
    pub(in crate::runtime) live: Arc<RunSendGate>,
    pub(in crate::runtime) receive: oneshot::Receiver<Result<ReportPrepared>>,
}
impl Drop for ReportJob {
    fn drop(&mut self) {
        self.live.close();
    }
}
pub(in crate::runtime) struct ReportPrepared {
    pub(in crate::runtime) reply: Reply,
    pub(in crate::runtime) authority: Arc<UsageReportAuthority>,
}

/// Apply the work budget before building evidence, so model citations can
/// only refer to the exact text actually sent in the prompt.
fn bounded_work_text(text: &str, remaining: &mut usize) -> (String, bool) {
    let mut output = String::new();
    for character in text.chars() {
        if matches!(character, '\u{0000}'..='\u{0008}' | '\u{000b}' | '\u{000c}' | '\u{000e}'..='\u{001f}')
        {
            continue;
        }
        let units = character.len_utf16();
        if units > *remaining {
            return (output, true);
        }
        *remaining -= units;
        output.push(character);
    }
    (output, false)
}

/// Reuse the broker's bounded, physically settled source read. A scope belongs
/// in the final authority only if some of this excerpt is actually serialized.
async fn read_excerpt(
    shared: &Shared,
    scope: crate::runtime::panes::BindingScope,
    live: Arc<RunSendGate>,
    deadline: Instant,
) -> agents::Result<(
    Option<sodashitsu_agent_usage::ReportExcerpt>,
    crate::runtime::panes::BindingScope,
)> {
    let ended_scope = scope.clone();
    shared
        .agent_usage
        .read_summary_record(
            scope,
            deadline,
            async move {
                tokio::select! { _ = live.ended() => {}, _ = ended_scope.report_ended() => {} }
            },
            |sources, context, engine, session| sources.report_excerpt(context, engine, session),
        )
        .await
}

struct WorkCollection {
    rows: Vec<serde_json::Value>,
    evidence: Vec<sodashitsu_protocol::agent_usage_analysis::Evidence>,
    scopes: Vec<BindingScope>,
    readings: Vec<serde_json::Value>,
    numeric_scopes: Vec<(usize, BindingScope)>,
    numeric_partial: bool,
    partial: bool,
}

async fn collect_work(
    shared: &Shared,
    caller: CallerGrant,
    roots: &[crate::runtime::panes::ResourceRoot],
    connection: &ConnectionGrant,
    live: Arc<RunSendGate>,
    deadline: Instant,
) -> WorkCollection {
    let mut result = WorkCollection {
        rows: Vec::new(),
        evidence: Vec::new(),
        scopes: Vec::new(),
        readings: Vec::new(),
        numeric_scopes: Vec::new(),
        numeric_partial: roots.len() > 64,
        partial: false,
    };
    let mut budget = 16_000;
    for root in roots.iter().take(64) {
        if Instant::now() >= deadline {
            result.numeric_partial = true;
            result.partial = true;
            break;
        }
        let request = match Request::new(root.workspace, root.pane, root.run) {
            Ok(request) => request,
            Err(_) => {
                result.partial = true;
                result.numeric_partial = true;
                continue;
            }
        };
        let target = match shared.agents.bind(caller.clone(), request) {
            Ok(target) => target,
            Err(_) => {
                result.partial = true;
                result.numeric_partial = true;
                continue;
            }
        };
        let scope = match tokio::time::timeout_at(
            deadline.into(),
            shared.panes.binding_scope(target),
        )
        .await
        {
            Ok(Ok(scope)) => scope,
            _ => {
                result.partial = true;
                result.numeric_partial = true;
                continue;
            }
        };
        let numeric_target = shared.agents.bind(caller.clone(), request);
        let numeric_scope = match numeric_target {
            Ok(target) => {
                tokio::time::timeout_at(deadline.into(), shared.panes.usage_scope(target, None))
                    .await
                    .ok()
                    .and_then(std::result::Result::ok)
            }
            Err(_) => None,
        };
        let numeric_read = match numeric_scope {
            Some(scope) => shared.agent_usage.read_current(scope, deadline).await,
            None => Err(agents::Failure::Changed),
        };
        match numeric_read {
            Ok((reading, numeric_scope)) => {
                if let Ok(encoded) = reading.encode(root.workspace, root.pane, root.run) {
                    if let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&encoded) {
                        if numeric_scope
                            .publish_report(connection, None, || {
                                numeric_scope.publish_usage(|| Ok(()))
                            })
                            .is_ok()
                        {
                            if let Some(row) = value.as_object_mut() {
                                for name in ["workspace_id", "pane_id", "run_id"] {
                                    row.remove(name);
                                }
                                let mut label_limit = 160;
                                let (label, clipped) =
                                    bounded_work_text(&root.label, &mut label_limit);
                                result.numeric_partial |= clipped;
                                row.insert("label".into(), serde_json::json!(label));
                            }
                            if value["status"] == "recorded" {
                                if numeric_scope.has_cursor_numbers() {
                                    result
                                        .numeric_scopes
                                        .push((result.readings.len(), numeric_scope));
                                }
                                result.readings.push(value);
                            }
                        } else {
                            result.numeric_partial = true;
                        }
                    } else {
                        result.numeric_partial = true;
                    }
                } else {
                    result.numeric_partial = true;
                }
            }
            Err(_) => result.numeric_partial = true,
        }
        if result.rows.len() >= 12 || budget == 0 {
            result.partial = true;
            continue;
        }
        let (excerpt, scope) = match read_excerpt(shared, scope, live.clone(), deadline).await {
            Ok((Some(excerpt), scope)) => (excerpt, scope),
            Ok((None, scope)) => (
                sodashitsu_agent_usage::ReportExcerpt {
                    messages: Vec::new(),
                    todos: Vec::new(),
                    partial: true,
                },
                scope,
            ),
            _ => {
                result.partial = true;
                continue;
            }
        };
        result.partial |= excerpt.partial;
        let mut messages = Vec::new();
        let mut todos = Vec::new();
        let row_index = result.rows.len();
        for message in excerpt.messages {
            let (text, clipped) = bounded_work_text(&message.text, &mut budget);
            result.partial |= clipped;
            if text.is_empty() {
                continue;
            }
            let reference = format!("work.items.{row_index}.messages.{}", messages.len());
            result
                .evidence
                .push(sodashitsu_protocol::agent_usage_analysis::Evidence {
                    reference: reference.clone(),
                    text: text.clone(),
                });
            messages.push(serde_json::json!({"ref":reference,"role":message.role,"text":text,"at":message.at}));
        }
        for todo in excerpt.todos {
            let (text, clipped) = bounded_work_text(&todo.text, &mut budget);
            result.partial |= clipped;
            if text.is_empty() {
                continue;
            }
            let reference = format!("work.items.{row_index}.todos.{}", todos.len());
            result
                .evidence
                .push(sodashitsu_protocol::agent_usage_analysis::Evidence {
                    reference: reference.clone(),
                    text: text.clone(),
                });
            todos.push(serde_json::json!({"ref":reference,"text":text,"status":todo.status}));
        }
        let mut summary = None;
        if let Some(Report::Reported {
            engine: ReportedEngine::Core(engine),
            session,
            ..
        }) = scope
            .check_report()
            .cloned()
            .ok()
            .filter(|_| Instant::now() < deadline)
        {
            let check_scope = scope.clone();
            let check_connection = connection.clone();
            let check_live = live.clone();
            let key = SourceKey {
                engine: engine.into(),
                session,
            };
            let cached = shared
                .files
                .load_summary_record_with_check(key, move |context| {
                    context.ensure_live().map_err(|_| Error::Closed)?;
                    if Instant::now() >= deadline {
                        return Err(Error::Closed);
                    }
                    check_scope
                        .publish_report(&check_connection, None, || {
                            let _live = check_live.lock_open().ok_or(agents::Failure::Cancelled)?;
                            if Instant::now() >= deadline {
                                return Err(agents::Failure::Cancelled);
                            }
                            Ok(())
                        })
                        .map_err(failure)
                })
                .await;
            if let Ok(Some(record)) = cached {
                let cursor = record.cursor.clone();
                let observed = record.observed_size;
                let ended_scope = scope.clone();
                let ended_live = live.clone();
                let checked = shared.agent_usage.read_summary_record(scope.clone(), deadline,
                    async move { tokio::select! { _ = ended_live.ended() => {}, _ = ended_scope.report_ended() => {} } },
                    move |sources, context, _, session| sources.verify_summary_cursor(context, engine.into(), session, &cursor)).await;
                if let Ok((Some(size), _)) = checked {
                    if size >= observed {
                        let stale = size > record.cursor.offset() || record.history_incomplete;
                        let mut item_budget = budget.min(1200);
                        let before = item_budget;
                        let (text, clipped) = bounded_work_text(&record.text, &mut item_budget);
                        budget -= before - item_budget;
                        result.partial |= clipped;
                        if !text.is_empty() {
                            if !stale {
                                result.evidence.push(wire::Evidence {
                                    reference: format!("work.items.{row_index}.summary"),
                                    text: text.clone(),
                                });
                            }
                            summary = Some(
                                serde_json::json!({"text":text,"stale":stale,"truncated":clipped}),
                            );
                        }
                    }
                }
            }
        }
        if messages.is_empty() && todos.is_empty() && summary.is_none() {
            continue;
        }
        let mut label_budget = 160;
        let (label, label_clipped) = bounded_work_text(&root.label, &mut label_budget);
        result.partial |= label_clipped;
        let workspace = shared.panes.source().current().ok().and_then(|d| {
            d.snapshot()
                .workspaces
                .iter()
                .find(|w| w.id == root.workspace)
                .map(|w| {
                    let mut limit = 160;
                    bounded_work_text(&w.label, &mut limit).0
                })
        });
        let identity = root.agent_identity();
        let display = *root.agent.borrow();
        let (kind, state, name) = match display {
            crate::runtime::panes::DisplayValue::Observed(observed, _) if identity.is_some() => {
                let target = sodashitsu_protocol::agent_keys::Target {
                    workspace_id: root.workspace,
                    pane_id: root.pane,
                    run_id: root.run,
                    agent_id: observed.agent.id(),
                };
                (
                    Some(observed.agent.kind()),
                    Some(observed.agent.state()),
                    shared
                        .agents
                        .names
                        .display_name(target, observed.agent.kind()),
                )
            }
            _ => (None, None, None),
        };
        result.rows.push(serde_json::json!({"available":true,"label":label,"workspace":workspace,"kind":kind,"state":state,"name":name,"messages":messages,"todos":todos,"summary":summary,"partial":excerpt.partial}));
        result.scopes.push(scope);
    }
    result.partial |= roots.len() > 64;
    result
}

fn labels(shared: &Shared) -> Result<std::collections::BTreeMap<String, String>> {
    use sha2::{Digest, Sha256};
    let document = shared.panes.source().current().map_err(|_| Error::Closed)?;
    let mut result = std::collections::BTreeMap::new();
    for workspace in &document.snapshot().workspaces {
        let hash = Sha256::digest(workspace.cwd.as_bytes());
        let key: String = hash[..12].iter().map(|b| format!("{b:02x}")).collect();
        let label = &workspace.label;
        if !label.is_empty()
            && label.len() <= 512
            && label.encode_utf16().count() <= 128
            && !label.chars().any(char::is_control)
        {
            result.entry(key).or_insert_with(|| label.clone());
        }
    }
    Ok(result)
}

fn group(g: &sodashitsu_protocol::agent_usage_insights::Group) -> serde_json::Value {
    serde_json::json!({"label":g.label,"input":g.input,"output":g.output,"cache_read":g.cache_read,
        "cache_write":g.cache_write,"total":g.total,"calls":g.calls,"tools":g.tools,
        "errors":g.errors,"known_results":g.known_results})
}

fn insight_projection(
    s: &sodashitsu_protocol::agent_usage_insights::Snapshot,
) -> serde_json::Value {
    let groups = |a: &[sodashitsu_protocol::agent_usage_insights::Group], limit: usize| {
        a.iter().take(limit).map(group).collect::<Vec<_>>()
    };
    serde_json::json!({"from":s.from,"to":s.to,"timezone":s.timezone,"as_of_ms":s.as_of_ms,
        "partial":s.partial,"collecting":s.collecting,"unsupported_kinds":s.unsupported_kinds,
        "totals":group(&s.totals),"previous":group(&s.previous),"by_role":groups(&s.by_role, 4),
        "by_kind":groups(&s.by_kind, 5),"by_model":groups(&s.by_model, 20),"by_project":groups(&s.by_project, 20),
        "tools":s.tools.iter().take(40).map(|t| serde_json::json!({"name":t.name,"category":t.category,"basis":t.basis,"nested":t.nested,"calls":t.calls,"success":t.success,"failed":t.failed,"unknown":t.unknown})).collect::<Vec<_>>(),"coverage":s.coverage})
}

fn insight_metrics(s: &sodashitsu_protocol::agent_usage_insights::Snapshot) -> Metrics {
    let main = s
        .by_role
        .iter()
        .find(|g| g.key == "main")
        .map(|g| g.total)
        .unwrap_or(0);
    let sub = s
        .by_role
        .iter()
        .find(|g| g.key == "sub")
        .map(|g| g.total)
        .unwrap_or(0);
    let sub_ratio = ratio(main, sub);
    let cache_ratio = ratio(s.totals.input, s.totals.cache_read);
    Metrics {
        tokens: Some(s.totals.total),
        tool_calls: Some(s.totals.tools),
        sub_ratio,
        cache_ratio,
        cost_usd: None,
    }
}

fn ratio(other: u64, part: u64) -> Option<f64> {
    other
        .checked_add(part)
        .filter(|n| *n > 0)
        .map(|n| part as f64 * 100.0 / n as f64)
}

pub(in crate::runtime) struct ReportReservation {
    service: Arc<Service>,
    pub(in crate::runtime) live: Arc<RunSendGate>,
}

#[cfg(test)]
mod tests {
    use super::{RunSendGate, Slots, SourceKey, bounded_work_text, group, ratio};
    use sodashitsu_protocol::agent_report::{Engine, SessionId};
    use std::sync::Arc;

    #[test]
    fn work_budget_preserves_unicode_boundaries_and_signals_clipping() {
        let mut budget = 3;
        assert_eq!(bounded_work_text("a😀b", &mut budget), ("a😀".into(), true));
        assert_eq!(budget, 0);
        assert_eq!(bounded_work_text("z", &mut budget), (String::new(), true));
        assert_eq!(bounded_work_text("", &mut budget), (String::new(), false));
        let mut budget = 5;
        assert_eq!(
            bounded_work_text("a\u{0}\r\t\nb", &mut budget),
            ("a\r\t\nb".into(), false)
        );
        assert_eq!(budget, 0);
    }

    #[test]
    fn known_zero_and_absent_denominator_are_distinct() {
        assert_eq!(ratio(0, 0), None);
        assert_eq!(ratio(4, 0), Some(0.0));
        assert_eq!(ratio(3, 1), Some(25.0));
        assert_eq!(ratio(u64::MAX, 1), None);
    }

    #[test]
    fn report_reservation_counts_toward_shared_logical_limit() {
        let mut slots = Slots::default();
        assert!(!slots.logical_full());
        slots.report = Some(Arc::new(RunSendGate::default()));
        assert!(!slots.logical_full());
        slots.reserved.push((
            SourceKey {
                engine: Engine::Claude.into(),
                session: SessionId::parse("11111111-1111-4111-8111-111111111111").unwrap(),
            },
            Arc::new(RunSendGate::default()),
        ));
        assert!(slots.logical_full());
        slots.report = None;
        assert!(!slots.logical_full());
    }

    #[test]
    fn prompt_group_exposes_label_but_not_opaque_key() {
        let g = sodashitsu_protocol::agent_usage_insights::Group {
            key: "secret-opaque-key".into(),
            label: "display".into(),
            total: 9,
            ..Default::default()
        };
        let projected = group(&g);
        assert_eq!(projected["label"], "display");
        assert_eq!(projected["total"], 9);
        assert!(projected.get("key").is_none());
        assert!(!projected.to_string().contains("secret-opaque-key"));
    }
}

impl Drop for ReportReservation {
    fn drop(&mut self) {
        let mut slots = self.service.slots.lock().unwrap_or_else(|e| e.into_inner());
        if slots
            .report
            .as_ref()
            .is_some_and(|gate| Arc::ptr_eq(gate, &self.live))
        {
            slots.report = None;
        }
        self.service.changed.notify_waiters();
    }
}

impl Service {
    pub(in crate::runtime) fn start_report(
        self: &Arc<Self>,
        shared: Arc<Shared>,
        secret: Secret,
        connection: ConnectionGrant,
        request: wire::Request,
    ) -> Result<ReportJob> {
        if shared.actor.is_some() || !connection.is_normal_for(&shared.clients) {
            return Err(Error::Unauthorized);
        }
        let reservation = self.reserve_report()?;
        let live = reservation.live.clone();
        let (send, receive) = oneshot::channel();
        let service = self.clone();
        let worker_live = live.clone();
        tokio::spawn(async move {
            let result = service
                .collect_and_run(shared, secret, connection, request, &reservation)
                .await;
            let _ = worker_live.while_open(|| send.send(result));
        });
        Ok(ReportJob { live, receive })
    }

    async fn collect_and_run(
        self: &Arc<Self>,
        shared: Arc<Shared>,
        secret: Secret,
        connection: ConnectionGrant,
        request: wire::Request,
        reservation: &ReportReservation,
    ) -> Result<ReportPrepared> {
        let deadline = Instant::now() + std::time::Duration::from_secs(8);
        let caller = shared.agents.caller(secret.clone()).map_err(failure)?;
        let (tx, rx) = oneshot::channel();
        tokio::select! { biased;
            _ = reservation.live.ended() => return Err(Error::Closed),
            r = tokio::time::timeout_at(deadline.into(), shared.panes.call(secret, crate::runtime::panes::Operation::ResourceRoots(connection.clone(), tx))) => { r.map_err(|_| Error::Unavailable)??; }
        }
        let mut roots = tokio::select! { biased;
            _ = reservation.live.ended() => return Err(Error::Closed),
            r = tokio::time::timeout_at(deadline.into(), rx) => r.map_err(|_| Error::Unavailable)?.map_err(|_| Error::Closed)?,
        };
        roots.sort_by_key(|root| {
            let value = *root.agent.borrow();
            let working = match value {
                crate::runtime::panes::DisplayValue::Observed(state, _) => {
                    root.agent_identity().is_some()
                        && state.agent.state() == sodashitsu_agent_observation::State::Working
                }
                _ => false,
            };
            !working
        });
        let mut metrics = Metrics {
            tokens: None,
            tool_calls: None,
            sub_ratio: None,
            cache_ratio: None,
            cost_usd: None,
        };
        let mut history = None;
        if let Some(query) = request.insights {
            let workspace_labels = labels(&shared)?;
            let busy_deadline = (Instant::now() + std::time::Duration::from_secs(6)).min(deadline);
            let snapshot = loop {
                match shared
                    .agent_usage
                    .insights(
                        shared.files.clone(),
                        connection.clone(),
                        query.clone(),
                        workspace_labels.clone(),
                        shared.operator_requests.launch_path(),
                        deadline,
                    )
                    .await
                {
                    Ok(value) => break value,
                    Err(agents::Failure::Busy)
                        if Instant::now() + std::time::Duration::from_millis(100)
                            < busy_deadline =>
                    {
                        tokio::select! { _ = reservation.live.ended() => return Err(Error::Closed), _ = tokio::time::sleep(std::time::Duration::from_millis(100)) => {} }
                    }
                    Err(error) => return Err(failure(error)),
                }
            };
            shared
                .agent_usage
                .insights_verify_namespace(shared.files.clone(), connection.clone(), deadline)
                .await
                .map_err(failure)?;
            connection.publish(|| ()).map_err(|_| Error::Closed)?;
            metrics = insight_metrics(&snapshot);
            history = Some(insight_projection(&snapshot));
        }
        let cost = if let Some(key) = request.account_key {
            let busy_deadline = (Instant::now() + std::time::Duration::from_secs(6)).min(deadline);
            let (cost, generation) = loop {
                match shared
                    .agent_usage
                    .account_cost(connection.clone(), key.clone(), deadline)
                    .await
                {
                    Ok(value) => break value,
                    Err(agents::Failure::Busy)
                        if Instant::now() + std::time::Duration::from_millis(100)
                            < busy_deadline =>
                    {
                        tokio::select! { _ = reservation.live.ended() => return Err(Error::Closed), _ = tokio::time::sleep(std::time::Duration::from_millis(100)) => {} }
                    }
                    Err(error) => return Err(failure(error)),
                }
            };
            let adopted = connection
                .publish(|| {
                    shared.agent_usage.publish_cost(&key, generation, || {
                        (cost.total_usd, serde_json::json!({
                            "total_usd": cost.total_usd,
                            "sessions": cost.sessions,
                            "unpriced_sessions": cost.unpriced_sessions,
                            "by_model": cost.by_model,
                            "by_effort": cost.by_effort,
                            "as_of_ms": cost.as_of_ms,
                            "partial": cost.partial,
                            "scanning": cost.scanning,
                            "scope": "アカウント累計であり期間指定はありません。記録された USD で、請求額ではありません。未価格のセッションは別に示します。"
                        }))
                    })
                })
                .map_err(|_| Error::Closed)?
                .ok_or(Error::Closed)?;
            metrics.cost_usd = adopted.0;
            Some(adopted.1)
        } else {
            None
        };
        let mut work = collect_work(
            &shared,
            caller,
            &roots,
            &connection,
            reservation.live.clone(),
            deadline,
        )
        .await;
        let mut rejected = std::collections::BTreeSet::new();
        work.numeric_scopes.retain(|(index, scope)| {
            let valid = scope
                .publish_report(&connection, None, || scope.publish_usage(|| Ok(())))
                .is_ok();
            if !valid {
                rejected.insert(*index);
            }
            valid
        });
        if !rejected.is_empty() {
            work.numeric_partial = true;
            work.readings = work
                .readings
                .into_iter()
                .enumerate()
                .filter_map(|(index, value)| (!rejected.contains(&index)).then_some(value))
                .collect();
        }
        let numeric_scopes: Vec<_> = work
            .numeric_scopes
            .into_iter()
            .map(|(_, scope)| scope)
            .collect();
        let history_has_data = history.as_ref().is_some_and(|v| {
            v["totals"]["calls"].as_u64().unwrap_or(0) > 0
                || v["totals"]["tools"].as_u64().unwrap_or(0) > 0
        });
        let cost_has_data = cost.as_ref().is_some_and(|cost| {
            cost["sessions"].as_u64().is_some_and(|count| count > 0)
                || cost["total_usd"].is_number()
        });
        if work.readings.is_empty() && !history_has_data && !cost_has_data && work.rows.is_empty() {
            return Err(Error::NotFound);
        }
        let data = serde_json::json!({"current_usage":work.readings,"current_usage_partial":work.numeric_partial,"history":history,"account_cost":cost,"work":{"items":work.rows,"partial":work.partial},"scope_note":"現在の pane の値と指定期間の履歴は別時点です。同じ会話が複数 pane に現れる場合があります。累計を最後のモデルに再帰属しません。"});
        let encoded = serde_json::to_string(&data).map_err(|_| Error::Internal)?;
        if encoded.encode_utf16().count() > 100_000 {
            return Err(Error::ObservationLimit);
        }
        let authority = Arc::new(
            UsageReportAuthority::new(
                shared.panes.source(),
                connection,
                work.scopes,
                numeric_scopes,
                reservation.live.clone(),
            )
            .map_err(failure)?,
        );
        let settings = Settings {
            engine: request.settings.engine.into(),
            model: request.settings.model.clone().unwrap_or_default(),
            effort: String::new(),
        }
        .normalized()?;
        let prompt = format!(
            "{}\n{}\n資料: {}",
            include_str!("report_instruction.txt"),
            include_str!("report_assessment.txt"),
            encoded
        )
        .into_bytes();
        let output = self
            .run_report(
                &shared,
                reservation,
                authority.clone(),
                settings,
                prompt,
                Instant::now() + PROCESS_SETUP_WAIT,
            )
            .await?;
        let document =
            Document::parse_fresh(&output, &work.evidence).map_err(|_| Error::InvalidInput)?;
        let updated_at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|v| u64::try_from(v.as_millis()).ok())
            .filter(|n| *n <= 9_007_199_254_740_991)
            .ok_or(Error::Internal)?;
        let reply = Reply {
            version: 1,
            text: document.text(),
            document,
            kind: request.settings.engine.as_str().into(),
            model: request.settings.model,
            updated_at_ms,
            metrics,
        };
        authority.publish(|| Ok(())).map_err(failure)?;
        Ok(ReportPrepared { reply, authority })
    }

    pub(in crate::runtime) fn reserve_report(self: &Arc<Self>) -> Result<ReportReservation> {
        let mut slots = self.slots.lock().map_err(|_| Error::Internal)?;
        if slots.stopping {
            return Err(Error::Closed);
        }
        if slots.report.is_some() || slots.logical_full() {
            return Err(Error::Busy);
        }
        let live = Arc::new(RunSendGate::default());
        slots.report = Some(live.clone());
        Ok(ReportReservation {
            service: self.clone(),
            live,
        })
    }

    /// Caller retains the reservation until the process operation physically settles.
    pub(in crate::runtime) async fn run_report(
        self: &Arc<Self>,
        shared: &Shared,
        reservation: &ReportReservation,
        authority: Arc<UsageReportAuthority>,
        settings: Settings,
        prompt: Vec<u8>,
        deadline: Instant,
    ) -> Result<String> {
        tokio::select! { biased;
            _ = reservation.live.ended() => return Err(Error::Closed),
            _ = authority.ended() => return Err(Error::Closed),
            r = tokio::time::timeout_at(deadline.into(), self.executor.prepare(settings.engine)) => {
                r.map_err(|_| Error::Busy)?.map_err(execution_failure)?;
            }
        }
        authority.publish(|| Ok(())).map_err(failure)?;
        let executor = self.executor.clone();
        let panes = shared.panes.clone();
        let execution_authority = authority.clone();
        let (sender, waiting) = watch::channel(());
        let queued =
            self.processes
                .start_waiting(PROCESS_SETUP_WAIT + executor::TIMEOUT, move |context| {
                    let _sender = sender;
                    let setup_deadline = context.deadline() - executor::TIMEOUT;
                    Ok(
                        executor.run(context, &settings, None, &prompt, |command, id| {
                            let key = match (id, settings.engine.core()) {
                                (Some(id), Some(engine)) => Some(Key {
                                    engine,
                                    session: id.clone(),
                                }),
                                (None, _) => None,
                                _ => return Err(executor::Failure::Invalid),
                            };
                            panes
                                .spawn_summary_process(
                                    command,
                                    key,
                                    SpawnAuthority::Report(execution_authority),
                                    waiting,
                                    setup_deadline,
                                )
                                .map_err(|_| executor::Failure::Cancelled)
                        }),
                    )
                });
        let operation = tokio::select! { biased;
            _ = reservation.live.ended() => return Err(Error::Closed),
            _ = authority.ended() => return Err(Error::Closed),
            r = tokio::time::timeout_at(deadline.into(), queued) => r.map_err(|_| Error::Busy)?.map_err(|_| Error::Busy)?,
        };
        let cancel = operation.cancellation();
        let work = operation.wait();
        tokio::pin!(work);
        let result = tokio::select! { biased;
            _ = reservation.live.ended() => { cancel.cancel(); cancel.settled().await; return Err(Error::Closed); },
            _ = authority.ended() => { cancel.cancel(); cancel.settled().await; return Err(Error::Closed); },
            r = &mut work => r,
        };
        let output = match result {
            Outcome::Finished(Ok(output)) => output.map_err(execution_failure)?,
            Outcome::TimedOut(cancel) | Outcome::Cancelled(cancel) => {
                cancel.settled().await;
                return Err(Error::Closed);
            }
            _ => return Err(Error::Internal),
        };
        authority.publish(|| Ok(())).map_err(failure)?;
        Ok(output.text)
    }
}
