//! Current control preamble for a private Linux terminal connection.
use std::net::SocketAddr;
use uuid::Uuid;

const MAGIC: &[u8; 4] = b"SDT1";
const MAX_ADDRESS_BYTES: usize = 64;
const SESSION_BYTES: usize = 43;
pub const REQUEST_BYTES: usize = 37;
pub const BOOTSTRAP_HEADER_BYTES: usize = 2;
pub const ACCEPTED: u8 = 1;
pub const INITIAL_TAB_PATH: &str = "/api/v1/terminal/initial-tab";
pub const FOCUS_TAB_PATH: &str = "/api/v1/terminal/focus-tab";
pub const ZOOM_TAB_PATH: &str = "/api/v1/terminal/zoom-tab";
pub const SPLIT_TAB_PATH: &str = "/api/v1/terminal/split-tab";

#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct TabFocus {
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub pane_id: Uuid,
    pub layout_digest: [u8; 32],
    pub runs: Vec<DisplayedRun>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_notice_id: Option<Uuid>,
}

#[cfg(feature = "json")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayedRun {
    pub pane_id: Uuid,
    pub run_id: Uuid,
}

#[cfg(feature = "json")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct TabSplit {
    pub layout_digest: [u8; 32],
    pub selected: DisplayedRun,
}

pub const MANAGE_TAB_PATH: &str = "/api/v1/terminal/manage-tab";
pub const MANAGE_TAB_BODY_BYTES: usize = 128 * 1024;
pub const MANAGE_WORKSPACE_PATH: &str = "/api/v1/terminal/manage-workspace";
pub const MANAGE_WORKSPACE_BODY_BYTES: usize = 128 * 1024;

pub const MANAGE_PANE_PATH: &str = "/api/v1/terminal/manage-pane";
pub const MANAGE_PANE_BODY_BYTES: usize = 128 * 1024;

pub const ARRANGE_PANE_PATH: &str = "/api/v1/terminal/arrange-pane";
pub const ARRANGE_PANE_BODY_BYTES: usize = 128 * 1024;

#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArrangementScreen {
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub selected_pane_id: Uuid,
    pub layout_digest: [u8; 32],
    pub visible_runs: Vec<DisplayedRun>,
    #[serde(deserialize_with = "required_option")]
    pub input: Option<DisplayedRun>,
    #[serde(deserialize_with = "required_option")]
    pub saved_focus: Option<TabManagementFocus>,
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArrangementWitness {
    pub edit_connection_id: Uuid,
    pub screen: ArrangementScreen,
    pub observed_digest: [u8; 32],
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArrangementPeer {
    pub pane_id: Uuid,
    #[serde(deserialize_with = "required_option")]
    pub label: Option<String>,
    pub running: bool,
    pub visible: bool,
}
#[cfg(feature = "json")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArrangementAxis {
    Right,
    Down,
}
#[cfg(feature = "json")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArrangementEdge {
    Left,
    Right,
    Up,
    Down,
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArrangementBoundary {
    pub split_id: Uuid,
    pub axis: ArrangementAxis,
    pub ratio: f64,
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArrangementIntent {
    Swap {
        peer_id: Uuid,
    },
    MoveEdge {
        peer_id: Uuid,
        edge: ArrangementEdge,
    },
    Replace {
        peer_id: Uuid,
    },
    Resize {
        split_id: Uuid,
        ratio: f64,
    },
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArrangementPlan {
    pub before: ArrangementWitness,
    pub intent: ArrangementIntent,
    #[serde(deserialize_with = "required_option")]
    pub split_id: Option<Uuid>,
    pub after: ArrangementWitness,
    pub plan_digest: [u8; 32],
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArrangementRequest {
    Begin {
        screen: ArrangementScreen,
    },
    Prepare {
        before: ArrangementWitness,
        intent: ArrangementIntent,
    },
    Apply {
        plan: ArrangementPlan,
    },
    Verify {
        expected: ArrangementWitness,
    },
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArrangementResult {
    Begun {
        before: ArrangementWitness,
        source: ArrangementPeer,
        peers: Vec<ArrangementPeer>,
        #[serde(deserialize_with = "required_option")]
        boundary: Option<ArrangementBoundary>,
    },
    Prepared {
        plan: ArrangementPlan,
    },
    NoChange {},
    Applied {
        after: ArrangementWitness,
    },
    Verified {},
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArrangementReply {
    Ok { result: ArrangementResult },
    Rejected { code: PaneManagementRejection },
    OutcomeUnknown {},
}

pub const MOVE_PANE_PATH: &str = "/api/v1/terminal/move-pane";
pub const MOVE_PANE_BODY_BYTES: usize = 128 * 1024;

#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransferDestination {
    Existing { workspace_id: Uuid, tab_id: Uuid },
    NewTab { workspace_id: Uuid },
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct TransferSource {
    pub screen: ArrangementScreen,
    pub edit_connection_id: Uuid,
    pub digest: [u8; 32],
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct TransferChoice {
    pub destination: TransferDestination,
    #[serde(deserialize_with = "required_option")]
    pub tab_label: Option<String>,
    #[serde(deserialize_with = "required_option")]
    pub anchor_id: Option<Uuid>,
    #[serde(deserialize_with = "required_option")]
    pub disabled: Option<TransferRejection>,
    pub digest: [u8; 32],
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct TransferTargetWorkspace {
    pub workspace_id: Uuid,
    pub label: String,
    pub choices: Vec<TransferChoice>,
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransferExpected {
    Before {
        source: TransferSource,
    },
    After {
        screen: ArrangementScreen,
        edit_connection_id: Uuid,
        previous_workspace_id: Uuid,
        previous_tab_id: Uuid,
        digest: [u8; 32],
    },
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct TransferPlan {
    pub source: TransferSource,
    pub destination: TransferDestination,
    pub choice_digest: [u8; 32],
    pub scope_digest: [u8; 32],
    pub reserved_id: Uuid,
    pub closes_tab: bool,
    pub closes_workspace: bool,
    pub after: TransferExpected,
    pub digest: [u8; 32],
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransferRequest {
    Begin {
        screen: ArrangementScreen,
    },
    Prepare {
        source: TransferSource,
        destination: TransferDestination,
        choice_digest: [u8; 32],
    },
    Apply {
        plan: TransferPlan,
    },
    Verify {
        expected: TransferExpected,
    },
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransferResult {
    Begun {
        source: TransferSource,
        source_label: String,
        targets: Vec<TransferTargetWorkspace>,
    },
    Prepared {
        plan: TransferPlan,
    },
    Applied {
        after: TransferExpected,
    },
    Verified {},
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferRejection {
    InvalidInput,
    Unauthorized,
    TargetChanged,
    Busy,
    Protected,
    DifferentWorktree,
    WorktreeUnavailable,
    Limit,
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransferReply {
    Ok { result: TransferResult },
    Rejected { code: TransferRejection },
    OutcomeUnknown {},
}

#[cfg(feature = "json")]
#[derive(Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum PaneManagementRequest {
    Manage {
        focus: TabFocus,
        action: PaneManagementAction,
    },
    Verify {
        action: PaneVerifyAction,
    },
}

#[cfg(feature = "json")]
#[derive(Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PaneManagementAction {
    Inspect {
        intent: PaneManagementIntent,
        #[serde(deserialize_with = "required_option")]
        origins: Option<OriginHints>,
    },
    Rename {
        digest: [u8; 32],
        #[serde(deserialize_with = "required_option")]
        label: Option<String>,
    },
    Close {
        digest: [u8; 32],
        origins: OriginHints,
    },
}

#[cfg(feature = "json")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PaneManagementIntent {
    Rename,
    Close,
}

#[cfg(feature = "json")]
#[derive(Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PaneVerifyAction {
    Verify {
        witness: PaneWitness,
        label: PaneLabelCheck,
    },
}

#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct OriginHints {
    pub tab: ReturnHint,
    pub workspace: ReturnHint,
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReturnHint {
    None {},
    Blocked {},
    Proof { origin: TabProof },
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct TabProof {
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub layout_digest: [u8; 32],
    pub runs: Vec<DisplayedRun>,
    pub selected_pane_id: Uuid,
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct PaneWitness {
    pub source: TabManagementFocus,
    #[serde(deserialize_with = "required_option")]
    pub destination: Option<TabProof>,
    #[serde(deserialize_with = "required_option")]
    pub global_focus: Option<TabManagementFocus>,
    pub workspace_count: usize,
    pub observed_scope_ids: Vec<Uuid>,
    pub observed_digest: [u8; 32],
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ClosePlan {
    pub impact: CloseImpact,
    pub after: PaneWitness,
}
#[cfg(feature = "json")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseImpact {
    Pane,
    Tab,
    Workspace,
    LastWorkspace,
}
#[cfg(feature = "json")]
#[derive(Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PaneLabelCheck {
    Equals {
        #[serde(deserialize_with = "required_option")]
        value: Option<String>,
    },
    Absent {},
}
#[cfg(feature = "json")]
#[derive(Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum PaneManagementReply {
    Ok { result: PaneManagementResult },
    Rejected { code: PaneManagementRejection },
    OutcomeUnknown {},
}
#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PaneManagementRejection {
    InvalidInput,
    Unauthorized,
    TargetChanged,
    Busy,
}
#[cfg(feature = "json")]
#[derive(Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PaneManagementResult {
    Context {
        target: TabManagementFocus,
        #[serde(deserialize_with = "required_option")]
        label: Option<String>,
        digest: [u8; 32],
        before: PaneWitness,
        #[serde(deserialize_with = "required_option")]
        close: Option<ClosePlan>,
    },
    Renamed {
        target: TabManagementFocus,
        #[serde(deserialize_with = "required_option")]
        label: Option<String>,
        after: PaneWitness,
    },
    Closed {
        target: TabManagementFocus,
        close: ClosePlan,
    },
    Verified {},
}

#[cfg(feature = "json")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceManagementRequest {
    pub focus: TabFocus,
    pub action: WorkspaceManagementAction,
}

#[cfg(feature = "json")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkspaceManagementAction {
    Inspect {},
    Add { digest: [u8; 32] },
    Rename { digest: [u8; 32], label: String },
    Close { digest: [u8; 32] },
}

#[cfg(feature = "json")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkspaceManagementReply {
    Ok { result: WorkspaceManagementResult },
    Rejected { code: TabManagementRejection },
    OutcomeUnknown {},
}

#[cfg(feature = "json")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkspaceManagementResult {
    Context {
        label: String,
        #[serde(deserialize_with = "required_option")]
        cwd: Option<String>,
        #[serde(deserialize_with = "required_option")]
        shell: Option<String>,
        tab_count: usize,
        pane_count: usize,
        last_workspace: bool,
        digest: [u8; 32],
    },
    Added {
        workspace_id: Uuid,
        tab_id: Uuid,
        layout_digest: [u8; 32],
        selected: DisplayedRun,
    },
    Renamed {},
    Closed {
        was_focused: bool,
        #[serde(deserialize_with = "required_option")]
        focus: Option<TabManagementFocus>,
    },
}

#[cfg(feature = "json")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct TabManagementRequest {
    pub focus: TabFocus,
    pub action: TabManagementAction,
}

#[cfg(feature = "json")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum TabManagementAction {
    Add {},
    Rename { label: String },
    Close { expected_pane_ids: Vec<Uuid> },
}

#[cfg(feature = "json")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum TabManagementReply {
    Ok { result: TabManagementResult },
    Rejected { code: TabManagementRejection },
    OutcomeUnknown {},
}

#[cfg(feature = "json")]
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum TabManagementResult {
    Added {
        tab_id: Uuid,
        layout_digest: [u8; 32],
        selected: DisplayedRun,
    },
    Renamed {},
    Closed {
        was_focused: bool,
        #[serde(deserialize_with = "required_option")]
        focus: Option<TabManagementFocus>,
    },
}

#[cfg(feature = "json")]
fn required_option<'de, D: serde::Deserializer<'de>, T: serde::Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    serde::Deserialize::deserialize(d)
}

#[cfg(feature = "json")]
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct TabManagementFocus {
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub pane_id: Uuid,
}

#[cfg(feature = "json")]
#[derive(Clone, Copy, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TabManagementRejection {
    InvalidInput,
    Unauthorized,
    TargetChanged,
    Busy,
    SpawnFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
    pub instance: Uuid,
    pub device: u64,
    pub inode: u64,
}

pub fn socket_name(instance: Uuid) -> String {
    format!("soda-tui-{instance}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Operation {
    IssueSession = 1,
    Http = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub scope: Scope,
    pub operation: Operation,
}

impl Request {
    pub fn encode(self) -> [u8; REQUEST_BYTES] {
        let mut bytes = [0; REQUEST_BYTES];
        bytes[..4].copy_from_slice(MAGIC);
        bytes[4] = self.operation as u8;
        bytes[5..21].copy_from_slice(self.scope.instance.as_bytes());
        bytes[21..29].copy_from_slice(&self.scope.device.to_be_bytes());
        bytes[29..].copy_from_slice(&self.scope.inode.to_be_bytes());
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let bytes: &[u8; REQUEST_BYTES] = bytes.try_into().ok()?;
        if &bytes[..4] != MAGIC {
            return None;
        }
        let operation = match bytes[4] {
            1 => Operation::IssueSession,
            2 => Operation::Http,
            _ => return None,
        };
        let instance = Uuid::from_bytes(bytes[5..21].try_into().ok()?);
        if instance.is_nil() {
            return None;
        }
        Some(Self {
            scope: Scope {
                instance,
                device: u64::from_be_bytes(bytes[21..29].try_into().ok()?),
                inode: u64::from_be_bytes(bytes[29..].try_into().ok()?),
            },
            operation,
        })
    }
}

pub struct Bootstrap<'a> {
    pub address: SocketAddr,
    pub session: &'a str,
}

impl<'a> Bootstrap<'a> {
    pub fn encode(&self) -> Option<Vec<u8>> {
        let address = loopback(self.address)?.to_string();
        if address.len() > MAX_ADDRESS_BYTES || !valid_session(self.session) {
            return None;
        }
        let mut bytes = Vec::with_capacity(BOOTSTRAP_HEADER_BYTES + address.len() + SESSION_BYTES);
        bytes.extend([ACCEPTED, address.len() as u8]);
        bytes.extend_from_slice(address.as_bytes());
        bytes.extend_from_slice(self.session.as_bytes());
        Some(bytes)
    }

    pub fn body_len(header: [u8; BOOTSTRAP_HEADER_BYTES]) -> Option<usize> {
        let address_len = usize::from(header[1]);
        (header[0] == ACCEPTED && (1..=MAX_ADDRESS_BYTES).contains(&address_len))
            .then_some(address_len + SESSION_BYTES)
    }

    pub fn decode(bytes: &'a [u8]) -> Option<Self> {
        let (head, body) = bytes.split_at_checked(BOOTSTRAP_HEADER_BYTES)?;
        let body_len = Self::body_len(head.try_into().ok()?)?;
        if body.len() != body_len {
            return None;
        }
        let (address, session) = body.split_at(usize::from(head[1]));
        let address = loopback(std::str::from_utf8(address).ok()?.parse().ok()?)?;
        let session = std::str::from_utf8(session).ok()?;
        valid_session(session).then_some(Self { address, session })
    }
}

fn loopback(address: SocketAddr) -> Option<SocketAddr> {
    (address.ip().is_loopback() && address.port() != 0).then_some(address)
}

fn valid_session(session: &str) -> bool {
    session.len() == SESSION_BYTES
        && session
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCOPE: Scope = Scope {
        instance: Uuid::from_u128(0x1234),
        device: 0x0102030405060708,
        inode: 0x090a0b0c0d0e0f10,
    };
    const SESSION: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    #[cfg(feature = "json")]
    #[test]
    fn management_wire_rejects_unknown_fields_and_outcomes() {
        let focus = serde_json::json!({"workspace_id":Uuid::from_u128(1),"tab_id":Uuid::from_u128(2),"pane_id":Uuid::from_u128(3),"layout_digest":vec![0; 32],"runs":[]});
        let request = serde_json::json!({"focus":focus,"action":{"op":"add"}});
        assert!(serde_json::from_value::<TabManagementRequest>(request.clone()).is_ok());
        let mut bad = request;
        bad["action"]["extra"] = true.into();
        assert!(serde_json::from_value::<TabManagementRequest>(bad).is_err());
        assert!(
            serde_json::from_str::<TabManagementReply>(
                r#"{"status":"outcome_unknown","extra":true}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<TabManagementReply>(r#"{"status":"rejected","code":"other"}"#)
                .is_err()
        );
        assert!(
            serde_json::from_str::<TabManagementReply>(
                r#"{"status":"ok","result":{"op":"closed","was_focused":true}}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<TabManagementReply>(
                r#"{"status":"ok","result":{"op":"closed","was_focused":true,"focus":null}}"#
            )
            .is_ok()
        );
    }

    #[cfg(feature = "json")]
    #[test]
    fn workspace_wire_requires_nullable_fields_and_rejects_unknown_fields() {
        let focus = serde_json::json!({"workspace_id":Uuid::from_u128(1),"tab_id":Uuid::from_u128(2),"pane_id":Uuid::from_u128(3),"layout_digest":vec![0;32],"runs":[]});
        let request = serde_json::json!({"focus":focus,"action":{"op":"inspect"}});
        assert!(serde_json::from_value::<WorkspaceManagementRequest>(request.clone()).is_ok());
        let mut bad = request;
        bad["action"]["extra"] = true.into();
        assert!(serde_json::from_value::<WorkspaceManagementRequest>(bad).is_err());
        let context = serde_json::json!({"status":"ok","result":{"op":"context","label":"","cwd":null,"shell":null,"tab_count":1,"pane_count":1,"last_workspace":true,"digest":vec![0;32]}});
        assert!(serde_json::from_value::<WorkspaceManagementReply>(context.clone()).is_ok());
        let mut missing = context;
        missing["result"].as_object_mut().unwrap().remove("cwd");
        assert!(serde_json::from_value::<WorkspaceManagementReply>(missing).is_err());
        assert!(
            serde_json::from_str::<WorkspaceManagementReply>(
                r#"{"status":"ok","result":{"op":"closed","was_focused":true}}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<WorkspaceManagementReply>(
                r#"{"status":"ok","result":{"op":"closed","was_focused":true,"focus":null}}"#
            )
            .is_ok()
        );
    }

    #[cfg(feature = "json")]
    #[test]
    fn pane_wire_requires_explicit_nullable_and_exact_shapes() {
        let focus = serde_json::json!({"workspace_id":Uuid::from_u128(1),"tab_id":Uuid::from_u128(2),"pane_id":Uuid::from_u128(3),"layout_digest":vec![0;32],"runs":[]});
        let mut request = serde_json::json!({"focus":focus,"action":{"op":"inspect","intent":"rename","origins":null}});
        assert!(serde_json::from_value::<PaneManagementRequest>(request.clone()).is_ok());
        request["action"].as_object_mut().unwrap().remove("origins");
        assert!(serde_json::from_value::<PaneManagementRequest>(request).is_err());
        let mut rename = serde_json::json!({"focus":focus,"action":{"op":"rename","digest":vec![0;32],"label":null}});
        assert!(serde_json::from_value::<PaneManagementRequest>(rename.clone()).is_ok());
        rename["action"].as_object_mut().unwrap().remove("label");
        assert!(serde_json::from_value::<PaneManagementRequest>(rename).is_err());
        let mut verify = serde_json::json!({"action":{"op":"verify","witness":{"source":{"workspace_id":Uuid::from_u128(1),"tab_id":Uuid::from_u128(2),"pane_id":Uuid::from_u128(3)},"destination":null,"global_focus":null,"workspace_count":1,"observed_scope_ids":[Uuid::from_u128(1)],"observed_digest":vec![0;32]},"label":{"op":"equals","value":null}}});
        assert!(serde_json::from_value::<PaneManagementRequest>(verify.clone()).is_ok());
        for field in ["destination", "global_focus"] {
            let mut missing = verify.clone();
            missing["action"]["witness"]
                .as_object_mut()
                .unwrap()
                .remove(field);
            assert!(serde_json::from_value::<PaneManagementRequest>(missing).is_err());
        }
        let mut missing_value = verify.clone();
        missing_value["action"]["label"]
            .as_object_mut()
            .unwrap()
            .remove("value");
        assert!(serde_json::from_value::<PaneManagementRequest>(missing_value).is_err());
        let mut extra_focus = verify.clone();
        extra_focus["focus"] = focus.clone();
        assert!(serde_json::from_value::<PaneManagementRequest>(extra_focus).is_err());
        verify["focus"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<PaneManagementRequest>(verify).is_err());
        let mut context = serde_json::json!({"status":"ok","result":{"op":"context","target":{"workspace_id":Uuid::from_u128(1),"tab_id":Uuid::from_u128(2),"pane_id":Uuid::from_u128(3)},"label":null,"digest":vec![0;32],"before":{"source":{"workspace_id":Uuid::from_u128(1),"tab_id":Uuid::from_u128(2),"pane_id":Uuid::from_u128(3)},"destination":null,"global_focus":null,"workspace_count":1,"observed_scope_ids":[Uuid::from_u128(1)],"observed_digest":vec![0;32]},"close":null}});
        assert!(serde_json::from_value::<PaneManagementReply>(context.clone()).is_ok());
        context["result"].as_object_mut().unwrap().remove("close");
        assert!(serde_json::from_value::<PaneManagementReply>(context).is_err());
        assert!(
            serde_json::from_str::<PaneManagementReply>(
                r#"{"status":"rejected","code":"spawn_failed"}"#
            )
            .is_err()
        );
    }

    #[cfg(feature = "json")]
    #[test]
    fn arrangement_wire_requires_nullable_fields_and_rejects_unknowns() {
        let id = Uuid::from_u128(1);
        let screen = serde_json::json!({"workspace_id":id,"tab_id":id,"selected_pane_id":id,"layout_digest":vec![0;32],"visible_runs":[],"input":null,"saved_focus":null});
        let req = serde_json::json!({"op":"begin","screen":screen});
        assert!(serde_json::from_value::<ArrangementRequest>(req.clone()).is_ok());
        for field in ["input", "saved_focus"] {
            let mut missing = req.clone();
            missing["screen"].as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<ArrangementRequest>(missing).is_err());
        }
        let mut extra = req;
        extra["screen"]["extra"] = true.into();
        assert!(serde_json::from_value::<ArrangementRequest>(extra).is_err());
    }

    #[cfg(feature = "json")]
    #[test]
    fn transfer_wire_requires_nullable_fields_and_has_bounded_maximum_choices() {
        let id = Uuid::from_u128(1);
        let dest = serde_json::json!({"kind":"new_tab","workspace_id":id});
        let choice = serde_json::json!({"destination":dest,"tab_label":null,"anchor_id":null,"disabled":null,"digest":vec![0;32]});
        assert!(serde_json::from_value::<TransferChoice>(choice.clone()).is_ok());
        for field in ["tab_label", "anchor_id", "disabled"] {
            let mut missing = choice.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<TransferChoice>(missing).is_err());
        }
        let mut extra = choice;
        extra["extra"] = true.into();
        assert!(serde_json::from_value::<TransferChoice>(extra).is_err());
        let source = TransferSource {
            screen: ArrangementScreen {
                workspace_id: id,
                tab_id: Uuid::from_u128(101),
                selected_pane_id: Uuid::from_u128(201),
                layout_digest: [255; 32],
                visible_runs: (0..64)
                    .map(|i| DisplayedRun {
                        pane_id: Uuid::from_u128(201 + i),
                        run_id: Uuid::from_u128(301 + i),
                    })
                    .collect(),
                input: Some(DisplayedRun {
                    pane_id: Uuid::from_u128(201),
                    run_id: Uuid::from_u128(301),
                }),
                saved_focus: Some(TabManagementFocus {
                    workspace_id: id,
                    tab_id: Uuid::from_u128(101),
                    pane_id: Uuid::from_u128(201),
                }),
            },
            edit_connection_id: Uuid::from_u128(401),
            digest: [255; 32],
        };
        let targets = (0..64)
            .map(|i| {
                let workspace_id = Uuid::from_u128(1 + i);
                let mut choices = Vec::new();
                if i != 0 {
                    choices.push(TransferChoice {
                        destination: TransferDestination::Existing {
                            workspace_id,
                            tab_id: Uuid::from_u128(101 + i),
                        },
                        tab_label: Some("\\\"".repeat(64)),
                        anchor_id: Some(Uuid::from_u128(201 + i)),
                        disabled: None,
                        digest: [255; 32],
                    });
                }
                choices.push(TransferChoice {
                    destination: TransferDestination::NewTab { workspace_id },
                    tab_label: None,
                    anchor_id: None,
                    disabled: None,
                    digest: [255; 32],
                });
                TransferTargetWorkspace {
                    workspace_id,
                    label: "\\\"".repeat(64),
                    choices,
                }
            })
            .collect();
        let reply = TransferReply::Ok {
            result: TransferResult::Begun {
                source,
                source_label: "\\\"".repeat(64),
                targets,
            },
        };
        assert!(serde_json::to_vec(&reply).unwrap().len() < MOVE_PANE_BODY_BYTES);
    }

    #[test]
    fn binds_both_intents_to_the_exact_server_and_state_identity() {
        for operation in [Operation::IssueSession, Operation::Http] {
            let request = Request {
                scope: SCOPE,
                operation,
            };
            let encoded = request.encode();
            assert_eq!(&encoded[..4], b"SDT1");
            assert_eq!(encoded[4], operation as u8);
            assert_eq!(&encoded[5..21], SCOPE.instance.as_bytes());
            assert_eq!(&encoded[21..], &(1..=16).collect::<Vec<u8>>());
            assert_eq!(Request::decode(&encoded), Some(request));
        }
        assert_eq!(
            socket_name(SCOPE.instance),
            "soda-tui-00000000-0000-0000-0000-000000001234"
        );
    }

    #[test]
    fn rejects_unknown_versions_intents_and_lengths() {
        let original = Request {
            scope: SCOPE,
            operation: Operation::Http,
        }
        .encode();
        let mut invalid = original;
        invalid[3] = b'2';
        assert_eq!(Request::decode(&invalid), None);
        invalid = original;
        invalid[4] = 3;
        assert_eq!(Request::decode(&invalid), None);
        invalid = original;
        invalid[5..21].fill(0);
        assert_eq!(Request::decode(&invalid), None);
        assert_eq!(Request::decode(&original[..36]), None);
        assert_eq!(Request::decode(&[0; 38]), None);
    }

    #[test]
    fn accepts_only_a_bounded_exact_loopback_bootstrap() {
        for address in ["127.0.0.1:43210", "[::1]:1234"] {
            let reply = Bootstrap {
                address: address.parse().unwrap(),
                session: SESSION,
            };
            let encoded = reply.encode().unwrap();
            let decoded = Bootstrap::decode(&encoded).unwrap();
            assert_eq!(decoded.address, reply.address);
            assert_eq!(decoded.session, reply.session);
            let mut surplus = encoded.clone();
            surplus.push(b'A');
            assert!(Bootstrap::decode(&surplus).is_none());
            assert!(Bootstrap::decode(&encoded[..encoded.len() - 1]).is_none());
        }
        for address in ["127.0.0.1:0", "0.0.0.0:1234", "192.0.2.1:1234"] {
            let encoded = format!("{address}{SESSION}");
            let mut wire = vec![ACCEPTED, address.len() as u8];
            wire.extend_from_slice(encoded.as_bytes());
            assert!(Bootstrap::decode(&wire).is_none());
        }
        assert_eq!(Bootstrap::body_len([ACCEPTED, 65]), None);
        assert_eq!(Bootstrap::body_len([0, 13]), None);
        let mut invalid = Bootstrap {
            address: "127.0.0.1:43210".parse().unwrap(),
            session: SESSION,
        }
        .encode()
        .unwrap();
        *invalid.last_mut().unwrap() = b'=';
        assert!(Bootstrap::decode(&invalid).is_none());
    }
}
