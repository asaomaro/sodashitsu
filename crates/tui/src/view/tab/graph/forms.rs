//! Local graph forms. Mutations are sent only from a freshly rendered confirmation.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sodashitsu_protocol::graph_pane::{
    self, AddRequest, ContinueRequest, Kind, Options, OptionsRequest, Phase, Receipt,
    ReceiptRequest,
};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Endpoint {
    Local(Uuid),
    Remote { machine_id: Uuid, pane_id: Uuid },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoteEndpoint {
    machine_id: Uuid,
    pane_id: Uuid,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum RawEndpoint {
    Local(Uuid),
    Remote(RemoteEndpoint),
}
impl<'de> serde::Deserialize<'de> for Endpoint {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match RawEndpoint::deserialize(deserializer)? {
            RawEndpoint::Local(id) => Ok(Self::Local(id)),
            RawEndpoint::Remote(r) => Ok(Self::Remote {
                machine_id: r.machine_id,
                pane_id: r.pane_id,
            }),
        }
    }
}
impl Endpoint {
    fn local(self) -> Option<Uuid> {
        match self {
            Self::Local(id) => Some(id),
            Self::Remote { .. } => None,
        }
    }
    fn short_label(self) -> String {
        match self {
            Self::Local(id) => short_id(id),
            Self::Remote {
                machine_id,
                pane_id,
            } => format!("{}:{}", short_id(machine_id), short_id(pane_id)),
        }
    }
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoteNode {
    key: Endpoint,
    x: f64,
    y: f64,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    revision: u64,
    paused: bool,
    links: Vec<Link>,
    #[serde(default)]
    remote_nodes: Vec<RemoteNode>,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    id: Uuid,
    from: Endpoint,
    to: Endpoint,
    rule: Rule,
    limit: u16,
    paused: bool,
    used: u16,
    user_paused: bool,
    limit_reached: bool,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Rule {
    Trigger {
        on: Transition,
        prompt: String,
        #[serde(deserialize_with = "nullable")]
        output_lines: Option<u16>,
        when_busy: Busy,
    },
    Supervise {},
    Approval {
        mode: ApprovalMode,
        output_lines: u16,
    },
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Transition {
    Done,
    Blocked,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Busy {
    Wait,
    Skip,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum ApprovalMode {
    Notify,
    Delegate,
}
fn nullable<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::deserialize(d)
}
impl Rule {
    fn kind(&self) -> &'static str {
        match self {
            Self::Trigger { .. } => "trigger",
            Self::Supervise { .. } => "supervise",
            Self::Approval { .. } => "approval",
        }
    }
    fn valid(&self) -> bool {
        match self {
            Self::Trigger {
                prompt,
                output_lines,
                ..
            } => {
                prompt.len() <= 8192
                    && output_lines.map_or_else(
                        || prompt.split("{output}").any(|s| !s.trim().is_empty()),
                        |n| (1..=500).contains(&n),
                    )
            }
            Self::Supervise {} => true,
            Self::Approval { output_lines, .. } => (1..=500).contains(output_lines),
        }
    }
}
fn valid_canonical_endpoint(v: &Value, remote_only: bool) -> Option<()> {
    if let Some(s) = v.as_str() {
        if remote_only {
            return None;
        }
        sodashitsu_protocol::pane_invocation::parse_id(s)?;
        return Some(());
    }
    let obj = v.as_object()?;
    if obj.len() != 2 {
        return None;
    }
    sodashitsu_protocol::pane_invocation::parse_id(obj.get("machine_id")?.as_str()?)?;
    sodashitsu_protocol::pane_invocation::parse_id(obj.get("pane_id")?.as_str()?)?;
    Some(())
}
impl Settings {
    fn decode(raw: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(raw).ok()?;
        // UUID's generic deserializer accepts noncanonical spellings; reject those here.
        for link in value.get("links")?.as_array()? {
            sodashitsu_protocol::pane_invocation::parse_id(link.get("id")?.as_str()?)?;
            valid_canonical_endpoint(link.get("from")?, false)?;
            valid_canonical_endpoint(link.get("to")?, false)?;
        }
        if let Some(nodes) = value.get("remote_nodes") {
            for node in nodes.as_array()? {
                valid_canonical_endpoint(node.get("key")?, true)?;
            }
        }
        let settings: Self = serde_json::from_value(value).ok()?;
        if settings.revision >= (1 << 53)
            || settings.links.len() > 512
            || settings.remote_nodes.len() > 64
        {
            return None;
        }
        let mut remote_keys = HashSet::new();
        for node in &settings.remote_nodes {
            if !matches!(node.key, Endpoint::Remote { .. })
                || !node.x.is_finite()
                || !node.y.is_finite()
                || node.x.abs() > 1_000_000.0
                || node.y.abs() > 1_000_000.0
                || !remote_keys.insert(node.key)
            {
                return None;
            }
        }
        let mut ids = HashSet::new();
        let mut directions = HashSet::new();
        let mut supervisors = HashSet::new();
        for l in &settings.links {
            if l.from == l.to
                || !ids.insert(l.id)
                || !directions.insert((l.from, l.to, l.rule.kind()))
                || (l.rule.kind() != "trigger" && !supervisors.insert((l.from, l.rule.kind())))
                || !(1..=100).contains(&l.limit)
                || l.used > 100
                || l.limit_reached != (l.used >= l.limit)
                || l.paused != (l.user_paused || l.limit_reached)
                || !l.rule.valid()
            {
                return None;
            }
        }
        Some(settings)
    }
}

#[derive(Clone)]
struct Draft {
    id: Option<Uuid>,
    from: usize,
    to: usize,
    kind: usize,
    on: bool,
    prompt: String,
    lines: String,
    busy: bool,
    mode: bool,
    limit: String,
}
impl Draft {
    fn new() -> Self {
        Self {
            id: None,
            from: 0,
            to: 1,
            kind: 0,
            on: false,
            prompt: String::new(),
            lines: String::new(),
            busy: false,
            mode: false,
            limit: "1".into(),
        }
    }
    fn rule(&self) -> Option<Rule> {
        let lines = || {
            self.lines
                .parse::<u16>()
                .ok()
                .filter(|n| (1..=500).contains(n))
        };
        let rule = match self.kind {
            0 => Rule::Trigger {
                on: if self.on {
                    Transition::Blocked
                } else {
                    Transition::Done
                },
                prompt: self.prompt.clone(),
                output_lines: if self.lines.is_empty() {
                    None
                } else {
                    Some(lines()?)
                },
                when_busy: if self.busy { Busy::Skip } else { Busy::Wait },
            },
            1 => Rule::Supervise {},
            _ => Rule::Approval {
                mode: if self.mode {
                    ApprovalMode::Delegate
                } else {
                    ApprovalMode::Notify
                },
                output_lines: lines()?,
            },
        };
        rule.valid().then_some(rule)
    }
    fn limit(&self) -> Option<u16> {
        self.limit
            .parse::<u16>()
            .ok()
            .filter(|v| (1..=100).contains(v))
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Pause,
    List,
    Edit,
    Save,
    Delete,
    Pane,
    PaneConfirm,
    Receipt,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Request {
    Settings,
    Update,
    Options,
    Add,
    Receipt,
    Continue,
}
pub(super) struct Command {
    pub(super) method: &'static str,
    pub(super) params: Option<Value>,
    request: Request,
}
pub(super) struct Form {
    page: Page,
    focus: usize,
    selected: usize,
    settings: Option<Settings>,
    draft: Draft,
    panes: Vec<(Uuid, Uuid, Uuid)>,
    tabs: Vec<(Uuid, Uuid)>,
    tab: usize,
    kind: usize,
    name: String,
    agent_name: String,
    supervisor: usize,
    options: Option<Options>,
    operation: Option<AddRequest>,
    receipt: Option<Receipt>,
    pending: Option<(u32, Request)>,
    pending_continue: Option<ContinueRequest>,
    notice: String,
    next_poll: Option<Instant>,
    pending_update: Option<Value>,
    attempt_uncertain: bool,
    uncertain_continue: Option<u16>,
    forget_finished: bool,
    names: HashMap<Uuid, String>,
    review_scroll: usize,
    cursor: usize,
}
impl Form {
    pub(super) fn open(
        key: u8,
        graph: &GraphScreen,
        metadata: &sodashitsu_domain::SessionDocument,
        tracked: Option<(AddRequest, Option<Receipt>, Option<u16>)>,
    ) -> (Self, Option<Command>) {
        let mut names = HashMap::new();
        let joined = graph
            .panes
            .iter()
            .filter_map(|p| {
                let workspace = metadata
                    .snapshot()
                    .workspaces
                    .iter()
                    .find(|w| w.id == p.workspace_id)?;
                let tab = workspace.tabs.iter().find(|t| t.id == p.tab_id)?;
                let pane = tab.panes.iter().find(|v| v.id == p.pane_id)?;
                names.insert(tab.id, format!("{} / {}", workspace.label, tab.label));
                names.insert(
                    pane.id,
                    pane.label.clone().unwrap_or_else(|| {
                        if p.kind == PaneKind::App {
                            "app".into()
                        } else {
                            "terminal".into()
                        }
                    }),
                );
                Some((p.workspace_id, p.tab_id, p.pane_id, p.kind))
            })
            .collect::<Vec<_>>();
        let (panes, tabs) = choices(&joined);
        let page = match key {
            b'p' => Page::Pause,
            b'l' => Page::List,
            _ => Page::Pane,
        };
        let mut form = Self {
            page,
            focus: 0,
            selected: 0,
            settings: None,
            draft: Draft::new(),
            panes,
            tabs,
            tab: 0,
            kind: 0,
            name: String::new(),
            agent_name: String::new(),
            supervisor: 0,
            options: None,
            operation: None,
            receipt: None,
            pending: None,
            pending_continue: None,
            notice: "Loading...".into(),
            next_poll: None,
            pending_update: None,
            attempt_uncertain: true,
            uncertain_continue: None,
            forget_finished: false,
            names,
            review_scroll: 0,
            cursor: usize::MAX,
        };
        let command = if page == Page::Pane {
            if let Some((operation, receipt, uncertain_continue)) = tracked {
                form.uncertain_continue = uncertain_continue;
                form.operation = Some(operation);
                form.receipt = receipt;
                form.page = Page::Receipt;
                form.read_receipt()
            } else {
                form.options_command()
            }
        } else {
            Some(Self::get_settings())
        };
        (form, command)
    }
    fn get_settings() -> Command {
        Command {
            method: "graph_links_get",
            params: None,
            request: Request::Settings,
        }
    }
    fn options_command(&mut self) -> Option<Command> {
        self.options = None;
        self.kind = 0;
        let &(workspace_id, tab_id) = self.tabs.get(self.tab)?;
        Some(Command {
            method: "graph_pane_options",
            params: Some(
                serde_json::to_value(OptionsRequest {
                    workspace_id,
                    tab_id,
                })
                .ok()?,
            ),
            request: Request::Options,
        })
    }
    pub(super) fn sent(&mut self, id: u32, cmd: &Command) {
        self.pending = Some((id, cmd.request));
        self.pending_continue = if cmd.request == Request::Continue {
            cmd.params
                .clone()
                .and_then(|v| serde_json::from_value(v).ok())
        } else {
            None
        };
        if matches!(cmd.request, Request::Add | Request::Continue) {
            self.attempt_uncertain = true;
            if cmd.request == Request::Continue {
                self.uncertain_continue = self.receipt.as_ref().map(|r| r.attempt);
            }
        }
    }
    pub(super) fn send_failed(&mut self) {
        self.notice = "Request unavailable; outcome may be unknown".into();
        self.next_poll = None;
        self.attempt_uncertain = true;
        if let Some(receipt) = &self.receipt {
            if matches!(receipt.phase, Phase::StartFailed | Phase::SupervisionFailed) {
                self.uncertain_continue = Some(receipt.attempt);
            }
        }
        if self.operation.is_some() {
            self.page = Page::Receipt;
        }
    }
    pub(super) fn pending_id(&self) -> Option<u32> {
        self.pending.map(|p| p.0)
    }
    pub(super) fn take_forget_finished(&mut self) -> bool {
        std::mem::take(&mut self.forget_finished)
    }
    pub(super) fn settings_current(&self, revision: u64) -> bool {
        self.settings
            .as_ref()
            .is_none_or(|s| s.revision == revision)
    }
    pub(super) fn reply(&mut self, id: u32, result: Result<String, String>) -> Option<Command> {
        let Some((expected, request)) = self.pending else {
            return None;
        };
        if id != expected {
            return None;
        }
        self.pending = None;
        let pending_continue = self.pending_continue.take();
        match result {
            Err(error) => {
                self.notice = format!("{error}; no automatic resend");
                if request == Request::Continue && matches!(error.as_str(), "busy" | "capacity") {
                    if let (Some(sent), Some(operation), Some(receipt)) = (
                        pending_continue.as_ref(),
                        self.operation.as_ref(),
                        self.receipt.as_ref(),
                    ) {
                        if sent.boot_id == operation.boot_id
                            && sent.operation_id == operation.operation_id
                            && sent.boot_id == receipt.boot_id
                            && sent.operation_id == receipt.operation_id
                            && sent.expected_attempt == receipt.attempt
                            && self.uncertain_continue == Some(sent.expected_attempt)
                        {
                            self.uncertain_continue = None;
                            self.attempt_uncertain = false;
                        }
                    }
                }
                match request {
                    Request::Update
                        if error == "revision_conflict"
                            || error == "outcome_unknown"
                            || error == "invalid_response" =>
                    {
                        return Some(Self::get_settings());
                    }
                    Request::Add | Request::Continue
                        if error == "outcome_unknown" || error == "invalid_response" =>
                    {
                        self.page = Page::Receipt;
                        self.next_poll = Some(Instant::now());
                    }
                    Request::Receipt => {
                        self.next_poll = None;
                        self.attempt_uncertain = true;
                    }
                    _ => (),
                }
            }
            Ok(raw) => match request {
                Request::Settings => {
                    if let Some(settings) = Settings::decode(&raw) {
                        self.settings = Some(settings);
                        if self.notice == "Loading..." {
                            self.notice = "Current settings".into();
                        }
                    } else {
                        self.notice = "Invalid settings response".into();
                    }
                }
                Request::Options => {
                    if let Some(options) = graph_pane::decode::<Options>(raw.as_bytes()) {
                        self.options = Some(options);
                        self.notice = "Choose fields, then review".into();
                    } else {
                        self.notice = "Invalid options response".into();
                    }
                }
                Request::Update => {
                    if matches!(self.page, Page::Save | Page::Delete) {
                        self.page = Page::List;
                        self.focus = 0;
                        self.pending_update = None;
                    }
                    self.notice = "Saved; reading current settings".into();
                    return Some(Self::get_settings());
                }
                Request::Add | Request::Receipt | Request::Continue => {
                    let receipt = graph_pane::decode::<Receipt>(raw.as_bytes());
                    if let Some(receipt) = receipt.filter(|r| {
                        self.operation
                            .as_ref()
                            .is_some_and(|op| crate::connection::tab::receipt_matches(op, r))
                    }) {
                        if self.receipt.as_ref().is_none_or(|previous| {
                            crate::connection::tab::receipt_advances(previous, &receipt)
                        }) {
                            if self
                                .uncertain_continue
                                .is_some_and(|expected| receipt.attempt > expected)
                            {
                                self.uncertain_continue = None;
                            }
                            self.receipt = Some(receipt);
                            self.attempt_uncertain = self.uncertain_continue.is_some();
                        }
                        self.page = Page::Receipt;
                        self.notice = "Operation status".into();
                        if self.receipt.as_ref().is_some_and(|r| !r.settled()) {
                            self.next_poll = Some(Instant::now() + Duration::from_secs(3));
                        }
                    } else {
                        self.notice = "Invalid receipt; outcome unknown".into();
                        self.page = Page::Receipt;
                        self.attempt_uncertain = true;
                        self.next_poll = None;
                    }
                }
            },
        }
        None
    }
    pub(super) fn poll(&mut self) -> Option<Command> {
        if self.pending.is_some() || !self.next_poll.is_some_and(|at| Instant::now() >= at) {
            return None;
        }
        self.next_poll = None;
        self.read_receipt()
    }
    fn read_receipt(&self) -> Option<Command> {
        let op = self.operation.as_ref()?;
        Some(Command {
            method: "graph_pane_receipt",
            params: Some(
                serde_json::to_value(ReceiptRequest {
                    boot_id: op.boot_id,
                    operation_id: op.operation_id,
                })
                .ok()?,
            ),
            request: Request::Receipt,
        })
    }
    fn update(&self, operation: Value) -> Option<Command> {
        let s = self.settings.as_ref()?;
        Some(Command {
            method: "graph_links_update",
            params: Some(json!({"base_revision":s.revision,"operations":[operation]})),
            request: Request::Update,
        })
    }
    fn count(&self) -> usize {
        match self.page {
            Page::Pause => 1,
            Page::List => self.settings.as_ref().map_or(1, |s| s.links.len() + 1),
            Page::Edit => 10,
            Page::Save | Page::Delete => 1,
            Page::Pane => {
                if self.selected_kind() == Kind::Shell {
                    5
                } else {
                    6
                }
            }
            Page::PaneConfirm => 1,
            Page::Receipt => 2,
        }
    }
    fn text_value(&self, text: &str, row: usize, width: usize) -> String {
        if self.focus != row {
            return text.to_owned();
        }
        let cursor = self.cursor.min(text.len());
        let before = &text[..cursor];
        let keep = width.saturating_div(3).max(1);
        let start = before
            .char_indices()
            .rev()
            .nth(keep)
            .map_or(0, |(i, c)| i + c.len_utf8());
        format!(
            "{}{}▏{}",
            if start > 0 { "…" } else { "" },
            &text[start..cursor],
            &text[cursor..]
        )
    }
    fn labels(&self, width: usize) -> Vec<String> {
        let short = |id: Uuid| id.to_string()[..8].to_owned();
        let pane = |i: usize| {
            self.panes.get(i).map_or("none".into(), |p| {
                format!(
                    "{} {}",
                    self.names.get(&p.2).map_or("syncing", String::as_str),
                    short(p.2)
                )
            })
        };
        match self.page {
            Page::Pause => vec![format!(
                "Confirm {} all",
                if self.settings.as_ref().is_some_and(|s| s.paused) {
                    "resume"
                } else {
                    "pause"
                }
            )],
            Page::List => {
                let mut rows: Vec<_> = self
                    .settings
                    .as_ref()
                    .into_iter()
                    .flat_map(|s| &s.links)
                    .map(|l| {
                        format!(
                            "{} {} -> {} {} {}",
                            short(l.id),
                            l.from.short_label(),
                            l.to.short_label(),
                            l.rule.kind(),
                            if l.paused { "paused" } else { "active" }
                        )
                    })
                    .collect();
                rows.push("+ Add link".into());
                rows
            }
            Page::Edit => vec![
                format!(
                    "From: {}{}",
                    pane(self.draft.from),
                    if self.draft.id.is_some() {
                        " (fixed)"
                    } else {
                        ""
                    }
                ),
                format!(
                    "To: {}{}",
                    pane(self.draft.to),
                    if self.draft.id.is_some() {
                        " (fixed)"
                    } else {
                        ""
                    }
                ),
                format!(
                    "Kind: {}{}",
                    ["trigger", "supervise", "approval"][self.draft.kind],
                    if self.draft.id.is_some() {
                        " (fixed)"
                    } else {
                        ""
                    }
                ),
                format!("On: {}", if self.draft.on { "blocked" } else { "done" }),
                format!("Prompt: {}", self.text_value(&self.draft.prompt, 4, width)),
                format!("Lines: {}", self.text_value(&self.draft.lines, 5, width)),
                format!(
                    "When busy: {}",
                    if self.draft.busy { "skip" } else { "wait" }
                ),
                format!(
                    "Approval: {}",
                    if self.draft.mode {
                        "delegate"
                    } else {
                        "notify"
                    }
                ),
                format!(
                    "Limit (1-100): {}",
                    self.text_value(&self.draft.limit, 8, width)
                ),
                "Review and confirm save".into(),
            ],
            Page::Save => vec!["Confirm save link".into()],
            Page::Delete => vec!["Confirm delete selected link".into()],
            Page::Pane => {
                let mut rows = vec![
                    format!(
                        "Tab: {}",
                        self.tabs.get(self.tab).map_or("none".into(), |p| format!(
                            "{} {}",
                            self.names.get(&p.1).map_or("syncing", String::as_str),
                            short(p.1)
                        ))
                    ),
                    format!("Kind: {}", self.kind_name()),
                    format!("Pane name: {}", self.text_value(&self.name, 2, width)),
                ];
                if self.selected_kind() != Kind::Shell {
                    rows.push(format!(
                        "Agent name (blank: auto): {}",
                        self.text_value(&self.agent_name, 3, width)
                    ));
                }
                rows.push(format!(
                    "Supervisor: {}",
                    if self.supervisor == 0 {
                        "none".into()
                    } else {
                        pane(self.supervisor - 1)
                    }
                ));
                rows.push("Review pane creation".into());
                rows
            }
            Page::PaneConfirm => vec!["Confirm create pane".into()],
            Page::Receipt => vec![
                "Refresh status".into(),
                if !self.attempt_uncertain
                    && self.receipt.as_ref().is_some_and(|r| {
                        r.settled()
                            && matches!(r.phase, Phase::StartFailed | Phase::SupervisionFailed)
                    })
                {
                    "Continue failed stage".into()
                } else {
                    "Continue unavailable".into()
                },
            ],
        }
    }
    fn kind_name(&self) -> &'static str {
        self.selected_kind().as_str()
    }
    fn selected_kind(&self) -> Kind {
        if self.kind == 0 {
            Kind::Shell
        } else {
            self.options
                .as_ref()
                .and_then(|o| o.engines.get(self.kind - 1))
                .copied()
                .map(Kind::Agent)
                .unwrap_or(Kind::Shell)
        }
    }
    pub(super) fn frame(&self, size: Size, cursor: CursorMode) -> String {
        let width = size.columns.min(240);
        let height = size.rows.min(83);
        let mut out = clear_and_heading(size, "Agent graph / settings", cursor);
        let title = match self.page {
            Page::Pause => "Pause or resume",
            Page::List => "Links: Enter edit, d delete",
            Page::Edit => "Link fields",
            Page::Save => "Review link",
            Page::Delete => "Delete link",
            Page::Pane => "Add pane",
            Page::PaneConfirm => "Review pane",
            Page::Receipt => "Pane operation",
        };
        position(&mut out, 0, 1);
        out.push_str(&safe_label(title, width));
        position(&mut out, 0, 2);
        out.push_str(&safe_label(&self.notice, width));
        let mut rows = self.labels(width);
        if self.page == Page::Save {
            if let Some(op) = &self.pending_update {
                let mut detail = wrap(&format!("{}", op), width.saturating_sub(2).max(1));
                detail.append(&mut rows);
                rows = detail;
            }
        }
        if self.page == Page::Pause {
            rows.insert(
                0,
                format!(
                    "Current: {}",
                    if self.settings.as_ref().is_some_and(|s| s.paused) {
                        "paused"
                    } else {
                        "active"
                    }
                ),
            );
        }
        if self.page == Page::PaneConfirm {
            if let Some(op) = &self.operation {
                let mut detail = Vec::new();
                for value in [
                    format!(
                        "Tab: {} {}",
                        self.names.get(&op.tab_id).map_or("syncing", String::as_str),
                        short_id(op.tab_id)
                    ),
                    format!("Anchor: {}", short_id(op.anchor_pane_id)),
                    format!("Kind: {:?}", op.kind),
                    format!("Pane name: {}", op.name),
                    format!(
                        "Agent name: {}",
                        if op.kind == Kind::Shell {
                            "not applicable"
                        } else {
                            op.agent_name.as_ref().map_or("auto", |name| name.as_str())
                        }
                    ),
                    format!(
                        "Supervisor: {}",
                        op.supervisor.map_or("none".into(), short_id)
                    ),
                ] {
                    detail.extend(wrap(&value, width.saturating_sub(2).max(1)));
                }
                detail.append(&mut rows);
                rows = detail;
            }
        }
        if self.page == Page::Delete {
            if let Some(link) = self
                .settings
                .as_ref()
                .and_then(|s| s.links.get(self.selected))
            {
                rows.insert(
                    0,
                    format!(
                        "{} {} -> {} {}",
                        short_id(link.id),
                        link.from.short_label(),
                        link.to.short_label(),
                        link.rule.kind()
                    ),
                );
            }
        }
        if self.page == Page::Receipt {
            if let Some(r) = &self.receipt {
                let mut detail = vec![format!("{} (attempt {})", phase_label(r.phase), r.attempt)];
                if let Some(name) = &r.name_result {
                    detail.push(match name {
                        graph_pane::NameResult::Pending { name } => format!(
                            "Agent name: pending {}",
                            name.as_ref().map_or("", |n| n.as_str())
                        ),
                        graph_pane::NameResult::Bound { name, .. } => {
                            format!("Agent name: {}", name)
                        }
                        graph_pane::NameResult::Failed { name, reason } => format!(
                            "Agent name: {} ({})",
                            name.as_ref().map_or("unavailable", |n| n.as_str()),
                            name_reason_label(*reason)
                        ),
                    });
                }
                if let Some(reason) = r.reason {
                    detail.push(format!("Reason: {}", reason_label(reason)));
                }
                if let Some(l) = &r.location {
                    detail.push(format!(
                        "WS {} tab {}",
                        short_id(l.workspace_id),
                        short_id(l.tab_id)
                    ));
                    detail.push(format!(
                        "pane {} run {}",
                        short_id(l.pane_id),
                        l.run_id.map_or("none".into(), short_id)
                    ));
                }
                detail.append(&mut rows);
                rows = detail;
            } else {
                rows.insert(0, "Outcome unknown; check status".into());
            }
        }
        let prefix = rows.len().saturating_sub(self.count());
        let selected = self.focus + prefix;
        let available = height.saturating_sub(5);
        let start = if matches!(self.page, Page::Save | Page::PaneConfirm) {
            self.review_scroll.min(rows.len().saturating_sub(available))
        } else {
            selected.saturating_sub(available.saturating_sub(1))
        };
        for (line, row) in rows.iter().enumerate().skip(start).take(available) {
            position(&mut out, 0, 3 + line - start);
            out.push_str(&safe_label(
                &format!("{} {}", if line == selected { ">" } else { " " }, row),
                width,
            ));
        }
        if height > 0 {
            position(&mut out, 0, height - 1);
            out.push_str(&safe_label(
                if self.page == Page::Receipt {
                    "Tab move  Enter select  n new after completion  Esc"
                } else {
                    "Tab/arrows move  Space change  Enter select  Esc back"
                },
                width,
            ));
        }
        out
    }
    /// Returns (close, request, redraw fence). A fence discards the rest of the input batch.
    pub(super) fn key(&mut self, key: GraphKey, fresh: bool) -> (bool, Option<Command>, bool) {
        if matches!(key, GraphKey::Cancel) {
            if self.pending.is_some_and(|(_, request)| {
                matches!(request, Request::Add | Request::Continue | Request::Update)
            }) {
                return (true, None, true);
            }
            match self.page {
                Page::Edit | Page::Delete => {
                    self.page = Page::List;
                    self.focus = self.selected.min(self.count() - 1);
                    return (false, None, true);
                }
                Page::Save => {
                    self.page = Page::Edit;
                    self.focus = 9;
                    self.pending_update = None;
                    return (false, None, true);
                }
                Page::PaneConfirm => {
                    self.page = Page::Pane;
                    self.focus = self.count() - 1;
                    self.operation = None;
                    return (false, None, true);
                }
                _ => return (true, None, true),
            }
        }
        if self.pending.is_some() {
            return (false, None, false);
        }
        let bytes = match key {
            GraphKey::Key(bytes) => bytes,
            GraphKey::Paste(bytes) => {
                self.insert(&bytes);
                return (false, None, false);
            }
            GraphKey::InvalidPaste => {
                self.notice = "Invalid or oversized paste".into();
                return (false, None, false);
            }
            _ => return (false, None, false),
        };
        match bytes.as_slice() {
            b"\x1b[B" | b"\x1bOB" if matches!(self.page, Page::Save | Page::PaneConfirm) => {
                self.review_scroll = self.review_scroll.saturating_add(1);
                return (false, None, true);
            }
            b"\x1b[A" | b"\x1bOA" if matches!(self.page, Page::Save | Page::PaneConfirm) => {
                self.review_scroll = self.review_scroll.saturating_sub(1);
                return (false, None, true);
            }
            b"\t" | b"\x1b[B" | b"\x1bOB" => {
                self.focus = (self.focus + 1) % self.count();
                self.cursor = usize::MAX;
                return (false, None, true);
            }
            b"\x1b[Z" | b"\x1b[A" | b"\x1bOA" => {
                self.focus = (self.focus + self.count() - 1) % self.count();
                self.cursor = usize::MAX;
                return (false, None, true);
            }
            b"\x1b[D" | b"\x1bOD" if self.has_text_field() => {
                self.move_cursor(false);
                return (false, None, false);
            }
            b"\x1b[C" | b"\x1bOC" if self.has_text_field() => {
                self.move_cursor(true);
                return (false, None, false);
            }
            b"d" if self.page == Page::List
                && self
                    .settings
                    .as_ref()
                    .is_some_and(|s| self.focus < s.links.len()) =>
            {
                self.selected = self.focus;
                self.page = Page::Delete;
                self.focus = 0;
                return (false, None, true);
            }
            b"n" if self.page == Page::Receipt
                && !self.attempt_uncertain
                && self.receipt.as_ref().is_some_and(|r| {
                    r.settled() && matches!(r.phase, Phase::Ready | Phase::Rejected)
                }) =>
            {
                self.forget_finished = true;
                self.operation = None;
                self.receipt = None;
                self.page = Page::Pane;
                self.focus = 0;
                let cmd = self.options_command();
                return (false, cmd, true);
            }
            b"\r" | b"\n" if self.page == Page::Edit && self.focus == 4 => {
                self.insert(b"\n");
                return (false, None, false);
            }
            b" " | b"\x1b[C" | b"\x1bOC" | b"\x1b[D" | b"\x1bOD" if self.cycle_field() => {
                let command = if self.page == Page::Pane && self.focus == 0 {
                    self.options_command()
                } else {
                    None
                };
                return (false, command, true);
            }
            b"\r" | b"\n" if self.cycle_field() => {
                let command = if self.page == Page::Pane && self.focus == 0 {
                    self.options_command()
                } else {
                    None
                };
                return (false, command, true);
            }
            b"\r" | b"\n" => {
                if !fresh {
                    self.notice = "Graph is stale; refresh before confirming".into();
                    return (false, None, true);
                }
                let command = match self.page {
                    Page::Pause => self
                        .settings
                        .as_ref()
                        .and_then(|s| self.update(json!({"op":"pause_all","paused":!s.paused}))),
                    Page::List => {
                        let Some(s) = &self.settings else {
                            return (false, None, false);
                        };
                        self.selected = self.focus;
                        if let Some(link) = s.links.get(self.focus) {
                            let (Some(from_id), Some(to_id)) = (link.from.local(), link.to.local())
                            else {
                                self.notice = "Remote link cannot be edited in local TUI".into();
                                return (false, None, true);
                            };
                            let (Some(from), Some(to)) = (
                                self.panes.iter().position(|p| p.2 == from_id),
                                self.panes.iter().position(|p| p.2 == to_id),
                            ) else {
                                self.notice = "Endpoints syncing; refresh graph".into();
                                return (false, None, true);
                            };
                            let mut d = Draft::new();
                            d.id = Some(link.id);
                            d.from = from;
                            d.to = to;
                            d.limit = link.limit.to_string();
                            match &link.rule {
                                Rule::Trigger {
                                    on,
                                    prompt,
                                    output_lines,
                                    when_busy,
                                } => {
                                    d.kind = 0;
                                    d.on = matches!(on, Transition::Blocked);
                                    d.prompt = prompt.clone();
                                    d.lines = output_lines.map_or(String::new(), |n| n.to_string());
                                    d.busy = matches!(when_busy, Busy::Skip);
                                }
                                Rule::Supervise {} => d.kind = 1,
                                Rule::Approval { mode, output_lines } => {
                                    d.kind = 2;
                                    d.mode = matches!(mode, ApprovalMode::Delegate);
                                    d.lines = output_lines.to_string();
                                }
                            }
                            self.draft = d;
                        } else {
                            self.draft = Draft::new();
                        }
                        self.page = Page::Edit;
                        self.focus = 0;
                        return (false, None, true);
                    }
                    Page::Edit if self.focus == 9 => {
                        let Some(rule) = self.draft.rule() else {
                            self.notice = "Invalid rule or output lines".into();
                            return (false, None, true);
                        };
                        let Some(limit) = self.draft.limit() else {
                            self.notice = "Limit must be 1-100".into();
                            return (false, None, true);
                        };
                        let (Some(from), Some(to)) = (
                            self.panes.get(self.draft.from),
                            self.panes.get(self.draft.to),
                        ) else {
                            self.notice = "Choose two panes".into();
                            return (false, None, true);
                        };
                        if from.2 == to.2 {
                            self.notice = "Endpoints must differ".into();
                            return (false, None, true);
                        }
                        let operation = if let Some(id) = self.draft.id {
                            json!({"op":"edit","id":id,"rule":rule,"limit":limit})
                        } else {
                            json!({"op":"add","from":from.2,"to":to.2,"rule":rule,"limit":limit})
                        };
                        self.pending_update = Some(operation);
                        self.page = Page::Save;
                        self.focus = 0;
                        self.review_scroll = 0;
                        return (false, None, true);
                    }
                    Page::Save => self
                        .pending_update
                        .clone()
                        .and_then(|operation| self.update(operation)),
                    Page::Delete => self
                        .settings
                        .as_ref()
                        .and_then(|s| s.links.get(self.selected))
                        .and_then(|l| self.update(json!({"op":"remove","id":l.id}))),
                    Page::Pane if self.focus == self.count() - 1 => {
                        let (Some(options), Some(&(workspace_id, tab_id))) =
                            (self.options.as_ref(), self.tabs.get(self.tab))
                        else {
                            self.notice = "Options unavailable".into();
                            return (false, None, true);
                        };
                        let supervisor = if self.supervisor == 0 {
                            None
                        } else {
                            self.panes.get(self.supervisor - 1).map(|p| p.2)
                        };
                        let agent_name = if self.selected_kind() == Kind::Shell
                            || self.agent_name.is_empty()
                        {
                            None
                        } else if let Some(name) =
                            sodashitsu_protocol::agent_names::AgentName::parse(&self.agent_name)
                        {
                            Some(name)
                        } else {
                            self.notice = "Agent name: lowercase letter followed by lowercase letters, digits, - or _ (max 32 bytes)".into();
                            return (false, None, true);
                        };
                        let request = AddRequest {
                            boot_id: options.boot_id,
                            operation_id: options.operation_id,
                            workspace_id,
                            tab_id,
                            anchor_pane_id: options.anchor_pane_id,
                            target_stamp: options.target_stamp.clone(),
                            name: self.name.clone(),
                            kind: self.selected_kind(),
                            agent_name,
                            supervisor,
                        };
                        let Ok(encoded) = serde_json::to_vec(&request) else {
                            return (false, None, true);
                        };
                        if graph_pane::decode::<AddRequest>(&encoded).is_none() {
                            self.notice = "Enter a valid name (1-1024 bytes)".into();
                            return (false, None, true);
                        }
                        self.operation = Some(request);
                        self.page = Page::PaneConfirm;
                        self.focus = 0;
                        self.review_scroll = 0;
                        return (false, None, true);
                    }
                    Page::PaneConfirm => self
                        .operation
                        .as_ref()
                        .and_then(|op| serde_json::to_value(op).ok())
                        .map(|params| Command {
                            method: "graph_pane_add",
                            params: Some(params),
                            request: Request::Add,
                        }),
                    Page::Receipt if self.focus == 0 => self.read_receipt(),
                    Page::Receipt if self.focus == 1 && !self.attempt_uncertain => self
                        .receipt
                        .as_ref()
                        .filter(|r| {
                            r.settled()
                                && matches!(r.phase, Phase::StartFailed | Phase::SupervisionFailed)
                        })
                        .and_then(|r| {
                            let request = ContinueRequest {
                                boot_id: r.boot_id,
                                operation_id: r.operation_id,
                                expected_attempt: r.attempt,
                            };
                            Some(Command {
                                method: "graph_pane_continue",
                                params: Some(serde_json::to_value(request).ok()?),
                                request: Request::Continue,
                            })
                        }),
                    _ => None,
                };
                if command.is_none() {
                    self.notice = "Complete the required fields".into();
                }
                return (false, command, true);
            }
            b"\x7f" | b"\x08" => {
                self.backspace();
                return (false, None, false);
            }
            _ => {
                self.insert(&bytes);
            }
        }
        (false, None, false)
    }
    fn text_field(&mut self) -> Option<&mut String> {
        match (self.page, self.focus) {
            (Page::Pane, 2) => Some(&mut self.name),
            (Page::Pane, 3) if self.kind != 0 => Some(&mut self.agent_name),
            (Page::Edit, 4) => Some(&mut self.draft.prompt),
            (Page::Edit, 5) => Some(&mut self.draft.lines),
            (Page::Edit, 8) => Some(&mut self.draft.limit),
            _ => None,
        }
    }
    fn has_text_field(&self) -> bool {
        matches!(
            (self.page, self.focus),
            (Page::Pane, 2) | (Page::Edit, 4 | 5 | 8)
        ) || (self.page == Page::Pane && self.focus == 3 && self.kind != 0)
    }
    fn move_cursor(&mut self, right: bool) {
        let cursor = self.cursor;
        if let Some(field) = self.text_field() {
            let current = cursor.min(field.len());
            self.cursor = if right {
                field[current..]
                    .chars()
                    .next()
                    .map_or(current, |c| current + c.len_utf8())
            } else {
                field[..current].char_indices().last().map_or(0, |(i, _)| i)
            };
        }
    }
    fn backspace(&mut self) {
        let cursor = self.cursor;
        if let Some(field) = self.text_field() {
            let current = cursor.min(field.len());
            if let Some((index, _)) = field[..current].char_indices().last() {
                field.drain(index..current);
                self.cursor = index;
            }
        }
    }
    fn insert(&mut self, bytes: &[u8]) {
        let cursor = self.cursor;
        let multiline = self.page == Page::Edit && self.focus == 4;
        let Some(field) = self.text_field() else {
            return;
        };
        let Ok(text) = std::str::from_utf8(bytes) else {
            return;
        };
        let clean:String=text.chars().filter(|c| (!c.is_control() || (multiline && *c=='\n')) && !matches!(*c,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')).collect();
        let index = cursor.min(field.len());
        if field.len() + clean.len() <= 8192 {
            field.insert_str(index, &clean);
            self.cursor = index + clean.len();
        }
    }
    fn cycle_field(&mut self) -> bool {
        match (self.page, self.focus) {
            (Page::Edit, 0) if self.draft.id.is_none() && !self.panes.is_empty() => {
                self.draft.from = (self.draft.from + 1) % self.panes.len()
            }
            (Page::Edit, 1) if self.draft.id.is_none() && !self.panes.is_empty() => {
                self.draft.to = (self.draft.to + 1) % self.panes.len()
            }
            (Page::Edit, 2) if self.draft.id.is_none() => {
                self.draft.kind = (self.draft.kind + 1) % 3
            }
            (Page::Edit, 3) => self.draft.on = !self.draft.on,
            (Page::Edit, 6) => self.draft.busy = !self.draft.busy,
            (Page::Edit, 7) => self.draft.mode = !self.draft.mode,
            (Page::Pane, 0) if !self.tabs.is_empty() => {
                self.tab = (self.tab + 1) % self.tabs.len();
                self.options = None;
                self.notice = "Loading tab options...".into();
            }
            (Page::Pane, 1) => {
                let count = 1 + self.options.as_ref().map_or(0, |o| o.engines.len());
                self.kind = (self.kind + 1) % count;
                if self.kind == 0 {
                    self.agent_name.clear();
                }
            }
            (Page::Pane, index) if index == self.count() - 2 => {
                self.supervisor = (self.supervisor + 1) % (self.panes.len() + 1)
            }
            _ => return false,
        }
        true
    }
}
fn short_id(id: Uuid) -> String {
    id.to_string()[..8].to_owned()
}
fn phase_label(phase: Phase) -> &'static str {
    match phase {
        Phase::Creating => "Creating pane",
        Phase::Starting => "Starting program",
        Phase::Supervising => "Setting supervisor",
        Phase::Ready => "Ready",
        Phase::StartFailed => "Program start failed",
        Phase::SupervisionFailed => "Supervisor setup failed",
        Phase::Rejected => "Request rejected",
        Phase::Unknown => "Outcome unknown",
    }
}
fn name_reason_label(reason: graph_pane::NameReason) -> &'static str {
    use graph_pane::NameReason;
    match reason {
        NameReason::NameConflict => "name already in use",
        NameReason::Capacity => "capacity reached",
        NameReason::Deadline => "time limit reached",
        NameReason::Unauthorized => "permission expired",
        NameReason::StartFailed => "program could not start",
        NameReason::StartUnconfirmed => "start not confirmed",
        NameReason::RunChanged => "run changed",
        NameReason::WrongEngine => "different agent observed",
        NameReason::Unobserved => "agent not observed",
        NameReason::Internal => "unexpected error",
    }
}
fn reason_label(reason: graph_pane::Reason) -> &'static str {
    match reason {
        graph_pane::Reason::Deadline => "Time limit reached",
        graph_pane::Reason::Unauthorized => "Permission expired",
        graph_pane::Reason::Changed => "Target changed",
        graph_pane::Reason::Capacity => "Capacity reached",
        graph_pane::Reason::StartFailed => "Program could not start",
        graph_pane::Reason::SaveFailed => "Could not save",
        graph_pane::Reason::OutcomeUnknown => "Outcome unknown",
        graph_pane::Reason::NameConflict => "Agent name is already in use",
        graph_pane::Reason::Internal => "Unexpected error",
    }
}
fn choices(
    joined: &[(Uuid, Uuid, Uuid, PaneKind)],
) -> (Vec<(Uuid, Uuid, Uuid)>, Vec<(Uuid, Uuid)>) {
    let mut panes = Vec::new();
    let mut tabs = Vec::new();
    for &(workspace, tab, pane, kind) in joined {
        if !tabs.contains(&(workspace, tab)) {
            tabs.push((workspace, tab));
        }
        if kind == PaneKind::Terminal {
            panes.push((workspace, tab, pane));
        }
    }
    (panes, tabs)
}
fn wrap(text: &str, width: usize) -> Vec<String> {
    use unicode_width::UnicodeWidthChar;
    let mut rows = Vec::new();
    let mut line = String::new();
    let mut cells = 0;
    for c in text.chars().filter(|c| !c.is_control() && !matches!(*c,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')) {
        let w=c.width().unwrap_or(0);
        if cells+w>width && !line.is_empty() { rows.push(std::mem::take(&mut line)); cells=0; }
        if w<=width { line.push(c); cells+=w; }
    }
    if !line.is_empty() {
        rows.push(line);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Form {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let tab = Uuid::from_u128(3);
        let ws = Uuid::from_u128(4);
        Form {
            page: Page::Pane,
            focus: 0,
            selected: 0,
            settings: Some(Settings {
                revision: 2,
                paused: false,
                links: vec![],
                remote_nodes: vec![],
            }),
            draft: Draft::new(),
            panes: vec![(ws, tab, a), (ws, tab, b)],
            tabs: vec![(ws, tab)],
            tab: 0,
            kind: 0,
            name: "new".into(),
            agent_name: String::new(),
            supervisor: 0,
            options: Some(Options {
                boot_id: Uuid::from_u128(5),
                operation_id: Uuid::from_u128(6),
                anchor_pane_id: a,
                target_stamp: "a".repeat(64),
                engines: vec![sodashitsu_protocol::agent_kind::AgentKind::Claude],
            }),
            operation: None,
            receipt: None,
            pending: None,
            pending_continue: None,
            notice: String::new(),
            next_poll: None,
            pending_update: None,
            attempt_uncertain: true,
            uncertain_continue: None,
            forget_finished: false,
            names: HashMap::new(),
            review_scroll: 0,
            cursor: usize::MAX,
        }
    }
    #[test]
    fn app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices() {
        let ws = Uuid::from_u128(1);
        let app_tab = Uuid::from_u128(2);
        let mixed_tab = Uuid::from_u128(3);
        let app = Uuid::from_u128(4);
        let other_app = Uuid::from_u128(5);
        let terminal = Uuid::from_u128(6);
        let (panes, tabs) = choices(&[
            (ws, app_tab, app, PaneKind::App),
            (ws, mixed_tab, other_app, PaneKind::App),
            (ws, mixed_tab, terminal, PaneKind::Terminal),
        ]);
        assert_eq!(tabs, vec![(ws, app_tab), (ws, mixed_tab)]);
        assert_eq!(panes, vec![(ws, mixed_tab, terminal)]);
        let mut form = fixture();
        form.panes = panes;
        form.tabs = tabs;
        form.tab = 0;
        let params = form.options_command().unwrap().params.unwrap();
        assert_eq!(params["tab_id"], json!(app_tab));
        form.supervisor = 1;
        assert!(form.labels(80)[3].contains(&short_id(terminal)));
    }
    fn enter() -> GraphKey {
        GraphKey::Key(vec![b'\r'])
    }
    #[test]
    fn add_requires_separate_review_and_freezes_payload() {
        let mut form = fixture();
        form.focus = 4;
        form.supervisor = 2;
        let (_, command, fence) = form.key(enter(), true);
        assert!(command.is_none() && fence && form.page == Page::PaneConfirm);
        let original = form.operation.clone().unwrap();
        form.name = "changed after review".into();
        let (_, command, _) = form.key(enter(), true);
        let params = command.unwrap().params.unwrap();
        let sent: AddRequest = serde_json::from_value(params).unwrap();
        assert_eq!(sent, original);
        assert_eq!(sent.supervisor, Some(Uuid::from_u128(2)));
    }
    #[test]
    fn escape_during_add_closes_without_losing_payload_or_late_receipt() {
        let mut form = fixture();
        form.focus = 4;
        form.key(enter(), true);
        let operation = form.operation.clone().unwrap();
        let command = form.key(enter(), true).1.unwrap();
        form.sent(17, &command);
        let (close, command, fence) = form.key(GraphKey::Cancel, true);
        assert!(close && command.is_none() && fence);
        assert_eq!(form.operation.as_ref(), Some(&operation));
        let receipt = Receipt {
            boot_id: operation.boot_id,
            operation_id: operation.operation_id,
            attempt: 1,
            phase: Phase::Ready,
            location: Some(graph_pane::Location {
                workspace_id: operation.workspace_id,
                tab_id: operation.tab_id,
                pane_id: Uuid::from_u128(7),
                run_id: Some(Uuid::from_u128(8)),
            }),
            reason: None,
            name_result: None,
        };
        assert!(
            form.reply(17, Ok(serde_json::to_string(&receipt).unwrap()))
                .is_none()
        );
        assert_eq!(form.receipt, Some(receipt));
        assert!(form.page == Page::Receipt && !form.attempt_uncertain);
        let frame = form.frame(
            Size {
                columns: 80,
                rows: 24,
            },
            CursorMode::Terminal,
        );
        assert!(frame.contains("Ready (attempt 1)"));
        assert!(!frame.contains("Reason:"));
    }
    #[test]
    fn unknown_never_continues_and_partial_requires_explicit_action() {
        let mut form = fixture();
        form.focus = 4;
        form.key(enter(), true);
        let op = form.operation.clone().unwrap();
        form.page = Page::Receipt;
        form.focus = 1;
        form.receipt = Some(Receipt {
            boot_id: op.boot_id,
            operation_id: op.operation_id,
            attempt: 1,
            phase: Phase::StartFailed,
            location: Some(graph_pane::Location {
                workspace_id: op.workspace_id,
                tab_id: op.tab_id,
                pane_id: Uuid::from_u128(7),
                run_id: None,
            }),
            reason: Some(graph_pane::Reason::StartFailed),
            name_result: None,
        });
        assert!(form.key(enter(), true).1.is_none());
        form.attempt_uncertain = false;
        assert_eq!(
            form.key(enter(), true).1.unwrap().method,
            "graph_pane_continue"
        );
        form.receipt.as_mut().unwrap().phase = Phase::Unknown;
        assert!(form.key(enter(), true).1.is_none());
    }
    #[test]
    fn conflict_reads_again_and_preserves_draft_without_resending() {
        let mut form = fixture();
        form.page = Page::Save;
        form.draft.prompt = "keep me".into();
        form.pending = Some((9, Request::Update));
        let command = form.reply(9, Err("revision_conflict".into())).unwrap();
        assert_eq!(command.method, "graph_links_get");
        assert_eq!(form.draft.prompt, "keep me");
        assert!(form.pending.is_none());
    }
    #[test]
    fn late_update_reply_does_not_fence_current_form_input() {
        let mut form = fixture();
        form.page = Page::Save;
        form.draft.prompt = "keep me".into();
        form.pending = Some((9, Request::Update));
        let mut first = false;

        let readback =
            apply_graph_form_reply(&mut form, 9, Err("outcome_unknown".into()), &mut first)
                .unwrap();
        assert!(first);
        assert_eq!(readback.method, "graph_links_get");
        form.sent(10, &readback);

        first = false;
        assert!(apply_graph_form_reply(&mut form, 9, Ok("{}".into()), &mut first).is_none());
        assert!(!first, "an ignored old reply must not activate the overlay");
        assert_eq!(form.pending_id(), Some(10));
        assert!(form.page == Page::Save);
        assert_eq!(form.draft.prompt, "keep me");

        assert!(
            apply_graph_form_reply(
                &mut form,
                10,
                Ok(r#"{"revision":3,"paused":false,"links":[]}"#.into()),
                &mut first,
            )
            .is_none()
        );
        assert!(
            first,
            "an accepted readback must activate the overlay even without a command"
        );
        assert_eq!(form.settings.as_ref().unwrap().revision, 3);

        first = false;
        assert!(apply_graph_form_reply(&mut form, 9, Ok("{}".into()), &mut first).is_none());
        assert!(!first);
        // The caller processes queued keys before it draws; an activation here
        // would clear the eligible Escape in write_overlay instead.
        if !first {
            let (close, command, fence) = form.key(GraphKey::Cancel, true);
            assert!(!close && command.is_none() && fence);
            assert!(form.page == Page::Edit);
        } else {
            panic!("late reply would discard Escape");
        }
    }
    #[test]
    fn paste_only_edits_text_and_narrow_output_filters_controls() {
        let mut form = fixture();
        form.focus = 2;
        form.key(GraphKey::Paste(b"x\x1b[31m\ny".to_vec()), true);
        assert!(form.name.contains("x[31my"));
        form.page = Page::PaneConfirm;
        form.operation = Some(AddRequest {
            boot_id: Uuid::from_u128(5),
            operation_id: Uuid::from_u128(6),
            workspace_id: Uuid::from_u128(4),
            tab_id: Uuid::from_u128(3),
            anchor_pane_id: Uuid::from_u128(1),
            target_stamp: "a".repeat(64),
            name: "\u{202e}abc".into(),
            kind: Kind::Shell,
            agent_name: None,
            supervisor: None,
        });
        let frame = form.frame(
            Size {
                columns: 27,
                rows: 11,
            },
            CursorMode::Terminal,
        );
        assert!(!frame.contains('\u{202e}'));
    }
    #[test]
    fn text_cursor_edits_unicode_without_executing_pasted_enter() {
        let mut form = fixture();
        form.focus = 2;
        form.name = "猫犬".into();
        form.key(GraphKey::Key(b"\x1b[D".to_vec()), true);
        form.key(GraphKey::Paste("\n鳥".as_bytes().to_vec()), true);
        assert_eq!(form.name, "猫鳥犬");
        assert!(form.page == Page::Pane && form.operation.is_none());
    }
    #[test]
    fn agent_name_is_separate_validated_and_frozen() {
        let mut form = fixture();
        form.kind = 1;
        assert!(form.labels(80)[2].starts_with("Pane name:"));
        assert!(form.labels(80)[3].starts_with("Agent name"));
        assert!(form.labels(80)[4].starts_with("Supervisor:"));
        form.focus = 5;
        form.agent_name = " ".into();
        assert!(form.key(enter(), true).1.is_none());
        assert!(form.operation.is_none());
        form.agent_name = "worker-1".into();
        form.key(enter(), true);
        let original = form.operation.clone().unwrap();
        assert_eq!(original.agent_name.unwrap().as_str(), "worker-1");
        form.agent_name = "changed".into();
        let sent: AddRequest =
            serde_json::from_value(form.key(enter(), true).1.unwrap().params.unwrap()).unwrap();
        assert_eq!(sent, original);
        let mut shell = fixture();
        shell.agent_name = "ignored".into();
        shell.focus = 4;
        shell.key(enter(), true);
        assert_eq!(shell.operation.unwrap().agent_name, None);
        let mut automatic = fixture();
        automatic.kind = 1;
        automatic.focus = 5;
        automatic.key(enter(), true);
        assert_eq!(automatic.operation.unwrap().agent_name, None);
    }
    #[test]
    fn pending_name_blocks_continue_and_old_readback_does_not_unlock_unknown_continue() {
        let mut form = fixture();
        form.kind = 1;
        form.focus = 5;
        form.key(enter(), true);
        let op = form.operation.clone().unwrap();
        let name = sodashitsu_protocol::agent_names::AgentName::parse("claude-1").unwrap();
        let mut receipt = Receipt {
            boot_id: op.boot_id,
            operation_id: op.operation_id,
            attempt: 1,
            phase: Phase::SupervisionFailed,
            location: Some(graph_pane::Location {
                workspace_id: op.workspace_id,
                tab_id: op.tab_id,
                pane_id: Uuid::from_u128(7),
                run_id: Some(Uuid::from_u128(8)),
            }),
            reason: Some(graph_pane::Reason::Capacity),
            name_result: Some(graph_pane::NameResult::Pending { name: Some(name) }),
        };
        form.page = Page::Receipt;
        form.focus = 1;
        form.receipt = Some(receipt.clone());
        form.attempt_uncertain = false;
        assert!(form.key(enter(), true).1.is_none());
        receipt.name_result = Some(graph_pane::NameResult::Bound {
            name,
            agent_id: Uuid::from_u128(9),
        });
        form.receipt = Some(receipt.clone());
        let command = form.key(enter(), true).1.unwrap();
        form.sent(3, &command);
        form.reply(3, Err("outcome_unknown".into()));
        let read = form.read_receipt().unwrap();
        form.sent(4, &read);
        form.reply(4, Ok(serde_json::to_string(&receipt).unwrap()));
        assert!(form.attempt_uncertain);
        assert!(form.key(enter(), true).1.is_none());
    }
    #[test]
    fn continue_busy_rejection_allows_manual_retry_but_uncertain_errors_do_not() {
        for (error, retry) in [
            ("busy", true),
            ("outcome_unknown", false),
            ("invalid_response", false),
        ] {
            let mut form = fixture();
            form.focus = 4;
            form.key(enter(), true);
            let op = form.operation.clone().unwrap();
            let receipt = Receipt {
                boot_id: op.boot_id,
                operation_id: op.operation_id,
                attempt: 1,
                phase: Phase::StartFailed,
                location: Some(graph_pane::Location {
                    workspace_id: op.workspace_id,
                    tab_id: op.tab_id,
                    pane_id: Uuid::from_u128(7),
                    run_id: None,
                }),
                reason: Some(graph_pane::Reason::StartFailed),
                name_result: None,
            };
            form.page = Page::Receipt;
            form.focus = 1;
            form.receipt = Some(receipt.clone());
            form.attempt_uncertain = false;
            let command = form.key(enter(), true).1.unwrap();
            form.sent(20, &command);
            // An unrelated response cannot decide this mutation.
            form.reply(19, Err("busy".into()));
            assert_eq!(form.pending_id(), Some(20));
            form.reply(20, Err(error.into()));
            let read = form.read_receipt().unwrap();
            form.sent(21, &read);
            form.reply(21, Ok(serde_json::to_string(&receipt).unwrap()));
            assert_eq!(form.key(enter(), true).1.is_some(), retry, "{error}");
        }
    }
    #[test]
    fn stale_continue_rejection_does_not_unlock_other_operation() {
        let mut form = fixture();
        form.focus = 4;
        form.key(enter(), true);
        let op = form.operation.clone().unwrap();
        form.receipt = Some(Receipt {
            boot_id: op.boot_id,
            operation_id: op.operation_id,
            attempt: 1,
            phase: Phase::StartFailed,
            location: Some(graph_pane::Location {
                workspace_id: op.workspace_id,
                tab_id: op.tab_id,
                pane_id: Uuid::from_u128(7),
                run_id: None,
            }),
            reason: Some(graph_pane::Reason::StartFailed),
            name_result: None,
        });
        form.page = Page::Receipt;
        form.focus = 1;
        form.attempt_uncertain = false;
        let command = form.key(enter(), true).1.unwrap();
        form.sent(20, &command);
        form.operation.as_mut().unwrap().operation_id = Uuid::from_u128(99);
        form.reply(20, Err("busy".into()));
        assert!(form.attempt_uncertain);
        assert_eq!(form.uncertain_continue, Some(1));
    }
    #[test]
    fn stale_graph_cannot_confirm_mutation() {
        let mut form = fixture();
        form.focus = 4;
        assert!(form.key(enter(), false).1.is_none());
        assert!(form.page == Page::Pane && form.operation.is_none());
    }
    #[test]
    fn review_transition_fences_the_tail_of_a_single_batch() {
        let mut form = fixture();
        form.focus = 4;
        let mut sent = Vec::new();
        for key in [enter(), enter()] {
            let (_, command, fence) = form.key(key, true);
            if let Some(command) = command {
                sent.push(command);
            }
            if fence {
                break;
            }
        }
        assert!(sent.is_empty());
        assert!(form.page == Page::PaneConfirm);
        assert_eq!(form.key(enter(), true).1.unwrap().method, "graph_pane_add");
    }
    #[test]
    fn settings_requires_public_usage_and_accepts_lowered_limits() {
        let mut value = json!({"revision":1,"paused":false,"links":[{
            "id":Uuid::from_u128(1),"from":Uuid::from_u128(2),"to":Uuid::from_u128(3),
            "rule":{"kind":"supervise"},"limit":1,"used":2,"user_paused":true,"limit_reached":true,"paused":true
        }]});
        assert!(Settings::decode(&value.to_string()).is_some());
        value["links"][0].as_object_mut().unwrap().remove("used");
        assert!(Settings::decode(&value.to_string()).is_none());
        value["links"][0]["used"] = json!(101);
        assert!(Settings::decode(&value.to_string()).is_none());
        value["links"][0]["used"] = json!(0);
        assert!(Settings::decode(&value.to_string()).is_none());
    }
    #[test]
    fn settings_decodes_remote_nodes_and_remote_endpoints_canonically() {
        let machine = Uuid::from_u128(10);
        let remote_pane = Uuid::from_u128(20);
        let local_pane = Uuid::from_u128(30);
        let value = json!({
            "revision": 2,
            "paused": false,
            "remote_nodes": [
                {"key": {"machine_id": machine, "pane_id": remote_pane}, "x": 10.0, "y": 20.0}
            ],
            "links": [{
                "id": Uuid::from_u128(1),
                "from": local_pane,
                "to": {"machine_id": machine, "pane_id": remote_pane},
                "rule": {"kind": "supervise"},
                "limit": 3,
                "used": 0,
                "user_paused": false,
                "limit_reached": false,
                "paused": false
            }]
        });
        let decoded = Settings::decode(&value.to_string()).expect("remote graph settings");
        assert_eq!(decoded.remote_nodes.len(), 1);
        assert_eq!(decoded.links.len(), 1);
        assert!(decoded.links[0].to.local().is_none());

        let bad_noncanonical = json!({
            "revision": 2,
            "paused": false,
            "remote_nodes": [
                {"key": {"machine_id": machine.to_string().to_uppercase(), "pane_id": remote_pane}, "x": 0.0, "y": 0.0}
            ],
            "links": []
        });
        assert!(Settings::decode(&bad_noncanonical.to_string()).is_none());
    }
}
