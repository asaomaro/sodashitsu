use crate::{
    Action, Close, Content, Data, Error, Format, Id, Kind, Name, Result, Send, Set, Target, Title,
    limits, rate::RunRates,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

// UTCメタデータはJavaScriptでも正確に表現できる範囲に限定する。
const MAX_WALL_MS: u64 = 253_402_300_799_999;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    mono_ms: u64,
    wall_ms: u64,
}

impl Now {
    pub fn new(mono_ms: u64, wall_ms: u64) -> Result<Self> {
        if wall_ms > MAX_WALL_MS {
            return Err(Error::Limit);
        }
        Ok(Self { mono_ms, wall_ms })
    }
    pub fn monotonic_ms(self) -> u64 {
        self.mono_ms
    }
    pub fn wall_ms(self) -> u64 {
        self.wall_ms
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    User,
    Project,
    Pane,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OwnerInfo {
    run_id: Id,
    #[serde(skip_serializing_if = "Option::is_none")]
    extension_id: Option<String>,
    scope: Scope,
}
impl OwnerInfo {
    pub fn id(&self) -> Id {
        self.run_id
    }
    pub fn extension_id(&self) -> Option<&str> {
        self.extension_id.as_deref()
    }
    pub fn scope(&self) -> Scope {
        self.scope
    }
}
/// 信頼する接続側が、承認済みrun・表示名・scope・登録時の許可を渡す。
/// 拡張から受け取るwireの項目ではない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    info: OwnerInfo,
    pane: Option<Id>,
    script_html: bool,
}
impl Owner {
    pub fn new(id: Id, extension_id: &str, scope: Scope, script_html: bool) -> Result<Self> {
        if scope == Scope::Pane
            || extension_id.is_empty()
            || extension_id.len() > 64
            || extension_id.chars().any(char::is_control)
        {
            return Err(Error::Invalid);
        }
        Ok(Self {
            info: OwnerInfo {
                run_id: id,
                extension_id: Some(extension_id.into()),
                scope,
            },
            pane: None,
            script_html,
        })
    }
    /// Construct from the server's proof of a live pane, after socket authentication.
    pub fn pane(run: Id, pane: Id) -> Result<Self> {
        if run == pane {
            return Err(Error::Invalid);
        }
        Ok(Self {
            info: OwnerInfo {
                run_id: run,
                extension_id: None,
                scope: Scope::Pane,
            },
            pane: Some(pane),
            script_html: true,
        })
    }

    pub fn id(&self) -> Id {
        self.info.id()
    }
    pub fn info(&self) -> &OwnerInfo {
        &self.info
    }
    pub fn script_html(&self) -> bool {
        self.script_html
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Metadata {
    #[serde(flatten)]
    target: Target,
    name: Name,
    owner: OwnerInfo,
    kind: Kind,
    format: Format,
    title: Option<Title>,
    size: u16,
    collapsed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    dock: Option<crate::Dock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    edge: Option<crate::Edge>,
    expires_at_ms: Option<u64>,
}
impl Metadata {
    pub fn target(&self) -> Target {
        self.target
    }
    pub fn name(&self) -> &Name {
        &self.name
    }
    pub fn owner(&self) -> &OwnerInfo {
        &self.owner
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn format(&self) -> Format {
        self.format
    }
    pub fn title(&self) -> Option<&Title> {
        self.title.as_ref()
    }
    pub fn size(&self) -> u16 {
        self.size
    }
    pub fn collapsed(&self) -> bool {
        self.collapsed
    }
    pub fn dock(&self) -> Option<crate::Dock> {
        self.dock
    }
    pub fn edge(&self) -> Option<crate::Edge> {
        self.edge
    }
    pub fn expires_at_ms(&self) -> Option<u64> {
        self.expires_at_ms
    }
}
#[derive(Clone, Debug)]
pub struct Snapshot {
    metadata: Metadata,
    content: Content,
}
#[derive(Clone, Debug)]
pub struct PreparedSend {
    metadata: Metadata,
    data: Data,
}
impl PreparedSend {
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }
    pub fn data(&self) -> &Data {
        &self.data
    }
}
#[derive(Clone, Debug)]
pub struct PreparedAction {
    metadata: Metadata,
    operation_id: Id,
    action: Action,
}
impl PreparedAction {
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }
    pub fn operation_id(&self) -> Id {
        self.operation_id
    }
    pub fn action(&self) -> &Action {
        &self.action
    }
}
impl Snapshot {
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }
    pub fn content(&self) -> &Content {
        &self.content
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClosedReason {
    Closed,
    Dismissed,
    Ttl,
    PaneClosed,
    OutOfScope,
    RunStopped,
    ScriptDisabled,
    RenderFailed,
    Navigated,
    Unresponsive,
    FocusSteal,
}
#[derive(Clone, Debug)]
pub struct Closed {
    metadata: Metadata,
    reason: ClosedReason,
    at_ms: u64,
}
impl Closed {
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }
    pub fn reason(&self) -> ClosedReason {
        self.reason
    }
    pub fn at_ms(&self) -> u64 {
        self.at_ms
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
    pub owners: usize,
    pub displays: usize,
    pub bytes: usize,
}
struct Entry {
    snapshot: Snapshot,
    deadline: Option<u64>,
}
struct Run {
    owner: Owner,
    rates: RunRates,
}
impl Entry {
    fn live(&self, now: Now) -> bool {
        self.deadline.is_none_or(|at| now.mono_ms < at)
    }
}
/// 読み手が保持するsnapshotとは独立して、現在の状態の容量を制限する。
/// 製品側ではsnapshot/IOの同時保持数も別途制限する。
pub struct Model {
    epoch: Id,
    owners: BTreeMap<Id, Run>,
    entries: BTreeMap<Id, Entry>,
    script_html: bool,
    last_mono: u64,
    focus_strikes: BTreeMap<Id, u8>,
    script_cooldown: BTreeMap<Id, u64>,
}
impl std::fmt::Debug for Model {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DisplayModel")
            .field("usage", &self.usage())
            .field("script_html", &self.script_html)
            .finish()
    }
}
impl Model {
    pub fn new(epoch: Id) -> Self {
        Self {
            epoch,
            owners: BTreeMap::new(),
            entries: BTreeMap::new(),
            script_html: false,
            last_mono: 0,
            focus_strikes: BTreeMap::new(),
            script_cooldown: BTreeMap::new(),
        }
    }
    pub fn epoch(&self) -> Id {
        self.epoch
    }
    pub fn script_enabled(&self) -> bool {
        self.script_html
    }
    pub fn usage(&self) -> Usage {
        Usage {
            owners: self.owners.len(),
            displays: self.entries.len(),
            bytes: self
                .entries
                .values()
                .map(|e| e.snapshot.content.bytes())
                .sum(),
        }
    }
    pub fn register_owner(&mut self, owner: Owner) -> Result<bool> {
        if let Some(current) = self.owners.get(&owner.id()) {
            return if current.owner == owner {
                Ok(false)
            } else {
                Err(Error::Conflict)
            };
        }
        if self.owners.len() >= limits::OWNER_SLOTS {
            return Err(Error::Limit);
        }
        self.owners.insert(
            owner.id(),
            Run {
                owner,
                rates: RunRates::new(),
            },
        );
        Ok(true)
    }
    pub fn owner(&self, id: Id) -> Option<&Owner> {
        self.owners.get(&id).map(|run| &run.owner)
    }
    fn owner_for_pane(&self, owner: Id, pane: Id) -> Result<&Run> {
        self.owners
            .get(&owner)
            .filter(|run| run.owner.pane.is_none_or(|bound| bound == pane))
            .ok_or(Error::NotFound)
    }

    fn time(&self, now: Now) -> Result<()> {
        if now.mono_ms < self.last_mono {
            Err(Error::Invalid)
        } else {
            Ok(())
        }
    }
    pub fn set(&mut self, owner: Id, input: Set, now: Now) -> Result<Metadata> {
        self.set_using(owner, input, now, &mut Id::new)
    }
    fn set_using(
        &mut self,
        owner: Id,
        input: Set,
        now: Now,
        generate: &mut impl FnMut() -> Result<Id>,
    ) -> Result<Metadata> {
        self.time(now)?;
        let run = self.owner_for_pane(owner, input.pane)?;
        let identity = &run.owner;
        if input.format == Format::ScriptHtml {
            if !identity.script_html {
                return Err(Error::Unsupported);
            }
            if !self.script_html {
                return Err(Error::ScriptDisabled);
            }
        }
        let old = self
            .entries
            .iter()
            .find(|(_, e)| {
                e.snapshot.metadata.target.pane() == input.pane
                    && e.snapshot.metadata.name == input.name
            })
            .map(|(id, e)| (*id, e));
        if input.format == Format::ScriptHtml
            && self
                .script_cooldown
                .get(&input.pane)
                .is_some_and(|until| now.mono_ms < *until)
        {
            return Err(Error::RateLimited);
        }
        if old.is_some_and(|(_, e)| e.snapshot.metadata.owner.id() != owner) {
            return Err(Error::Conflict);
        }
        let excluded = old.map(|(id, _)| id);
        let remaining = self.entries.iter().filter(|(id, _)| Some(**id) != excluded);
        let mut total = 0usize;
        let mut bytes = 0usize;
        let mut owned = 0usize;
        let mut owned_bytes = 0usize;
        let mut same_kind = 0usize;
        for (_, entry) in remaining {
            let meta = &entry.snapshot.metadata;
            let size = entry.snapshot.content.bytes();
            total += 1;
            bytes += size;
            if meta.owner.id() == owner {
                owned += 1;
                owned_bytes += size;
            }
            if meta.target.pane() == input.pane && meta.kind == input.kind {
                same_kind += 1;
            }
        }
        let kind_max = match input.kind {
            Kind::Panel => limits::PANELS_PER_PANE,
            Kind::Band => limits::BANDS_PER_PANE,
        };
        if total >= limits::TOTAL
            || owned >= limits::OWNER_DISPLAYS
            || same_kind >= kind_max
            || bytes
                .checked_add(input.content.bytes())
                .is_none_or(|v| v > limits::SERVER_BYTES)
            || owned_bytes
                .checked_add(input.content.bytes())
                .is_none_or(|v| v > limits::OWNER_BYTES)
        {
            return Err(Error::Limit);
        }
        let deadline = input
            .ttl_ms
            .map(|ttl| now.mono_ms.checked_add(ttl).ok_or(Error::Limit))
            .transpose()?;
        let expires_at_ms = input
            .ttl_ms
            .map(|ttl| {
                now.wall_ms
                    .checked_add(ttl)
                    .filter(|v| *v <= MAX_WALL_MS)
                    .ok_or(Error::Limit)
            })
            .transpose()?;
        let version = generate()?;
        let id = if let Some((id, old)) = old {
            if version == old.snapshot.metadata.target.version() || version == id {
                return Err(Error::Entropy);
            }
            id
        } else {
            let id = generate()?;
            if self.entries.contains_key(&id) || id == version {
                return Err(Error::Entropy);
            }
            id
        };
        let mut rates = run.rates;
        rates.set(input.content.bytes(), now)?;
        let metadata = Metadata {
            target: Target::new(input.pane, id, version),
            name: input.name,
            owner: identity.info.clone(),
            kind: input.kind,
            format: input.format,
            title: input.title,
            size: input.size,
            collapsed: input.collapsed,
            dock: input.dock,
            edge: input.edge,
            expires_at_ms,
        };
        let entry = Entry {
            snapshot: Snapshot {
                metadata: metadata.clone(),
                content: input.content,
            },
            deadline,
        };
        self.owners.get_mut(&owner).expect("checked owner").rates = rates;
        self.entries.insert(id, entry);
        self.last_mono = now.mono_ms;
        Ok(metadata)
    }
    pub fn list(&self, owner: Id, pane: Id, now: Now) -> Result<Vec<Metadata>> {
        self.time(now)?;
        self.owner_for_pane(owner, pane)?;
        let mut list: Vec<_> = self
            .entries
            .values()
            .filter(|e| {
                e.snapshot.metadata.owner.id() == owner
                    && e.snapshot.metadata.target.pane() == pane
                    && e.live(now)
            })
            .map(|e| e.snapshot.metadata.clone())
            .collect();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(list)
    }
    /// 画面側で現在のgrant・scope・購読・読み手の予算を検査してから使う。
    pub fn observe(&self, target: Target, now: Now) -> Result<Snapshot> {
        self.time(now)?;
        let entry = self
            .entries
            .get(&target.id())
            .filter(|e| e.snapshot.metadata.target == target && e.live(now))
            .ok_or(Error::NotFound)?;
        if entry.snapshot.metadata.format == Format::ScriptHtml && !self.script_html {
            return Err(Error::ScriptDisabled);
        }
        Ok(entry.snapshot.clone())
    }
    fn remove(&mut self, id: Id, reason: ClosedReason, now: Now) -> Closed {
        let entry = self.entries.remove(&id).expect("selected current entry");
        Closed {
            metadata: entry.snapshot.metadata,
            reason,
            at_ms: now.wall_ms,
        }
    }
    fn remove_where(
        &mut self,
        now: Now,
        reason: ClosedReason,
        select: impl Fn(&Entry) -> bool,
    ) -> Result<Vec<Closed>> {
        self.time(now)?;
        let ids: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, e)| select(e))
            .map(|(id, _)| *id)
            .collect();
        let closed = ids
            .into_iter()
            .map(|id| self.remove(id, reason, now))
            .collect();
        self.last_mono = now.mono_ms;
        Ok(closed)
    }
    pub fn close(&mut self, owner: Id, input: Close, now: Now) -> Result<Vec<Closed>> {
        self.time(now)?;
        let (pane, name) = match input {
            Close::Named { pane, name } => (pane, Some(name)),
            Close::All { pane } => (pane, None),
        };
        self.owner_for_pane(owner, pane)?;
        self.remove_where(now, ClosedReason::Closed, |e| {
            e.snapshot.metadata.owner.id() == owner
                && e.snapshot.metadata.target.pane() == pane
                && name
                    .as_ref()
                    .is_none_or(|name| name == &e.snapshot.metadata.name)
        })
    }
    pub fn dismiss(&mut self, target: Target, reason: ClosedReason, now: Now) -> Result<Closed> {
        self.time(now)?;
        self.observe(target, now)?;
        let closed = self.remove(target.id(), reason, now);
        self.last_mono = now.mono_ms;
        Ok(closed)
    }

    /// Handles screen-reported close/abuse events:
    /// - `FocusSteal`: 3-strike counter per pane; strikes 1-2 record without closing,
    ///   strike 3 closes all `script-html` displays on that pane and starts a 60s cooldown.
    /// - `Navigated`: closes all `script-html` displays on that pane and starts a 60s cooldown.
    /// - Other reasons: dismisses the single target display.
    pub fn report_close(
        &mut self,
        target: Target,
        reason: ClosedReason,
        now: Now,
    ) -> Result<Vec<Closed>> {
        const COOLDOWN_MS: u64 = 300_000;
        self.time(now)?;
        let snap = self.observe(target, now)?;
        let pane = snap.metadata.target.pane();
        match reason {
            ClosedReason::FocusSteal => {
                let strikes = self.focus_strikes.entry(pane).or_insert(0);
                *strikes = strikes.saturating_add(1);
                if *strikes < 3 {
                    self.last_mono = now.mono_ms;
                    return Ok(Vec::new());
                }
                self.focus_strikes.remove(&pane);
                self.script_cooldown
                    .insert(pane, now.mono_ms.saturating_add(COOLDOWN_MS));
                self.remove_where(now, reason, |e| {
                    e.snapshot.metadata.target.pane() == pane
                        && e.snapshot.metadata.format == Format::ScriptHtml
                })
            }
            ClosedReason::Navigated => {
                if snap.metadata.format == Format::ScriptHtml {
                    self.focus_strikes.remove(&pane);
                    self.script_cooldown
                        .insert(pane, now.mono_ms.saturating_add(COOLDOWN_MS));
                    self.remove_where(now, reason, |e| {
                        e.snapshot.metadata.target.pane() == pane
                            && e.snapshot.metadata.format == Format::ScriptHtml
                    })
                } else {
                    Ok(vec![self.dismiss(target, reason, now)?])
                }
            }
            _ => Ok(vec![self.dismiss(target, reason, now)?]),
        }
    }
    pub fn expire(&mut self, now: Now) -> Result<Vec<Closed>> {
        self.remove_where(now, ClosedReason::Ttl, |e| !e.live(now))
    }
    pub fn next_deadline(&self) -> Option<u64> {
        self.entries.values().filter_map(|e| e.deadline).min()
    }
    /// recipient数や配送成功はここでは返さず、現在versionへ固定した値だけを用意する。
    pub fn prepare_send(&mut self, owner: Id, input: Send, now: Now) -> Result<PreparedSend> {
        self.time(now)?;
        let run = self.owner_for_pane(owner, input.pane())?;
        if !run.owner.script_html {
            return Err(Error::Unsupported);
        }
        if !self.script_html {
            return Err(Error::ScriptDisabled);
        }
        let entry = self
            .entries
            .values()
            .find(|entry| {
                let meta = &entry.snapshot.metadata;
                meta.target.pane() == input.pane()
                    && meta.name == *input.name()
                    && meta.owner.id() == owner
                    && entry.live(now)
            })
            .ok_or(Error::NotFound)?;
        if entry.snapshot.metadata.format != Format::ScriptHtml {
            return Err(Error::Unsupported);
        }
        let prepared = PreparedSend {
            metadata: entry.snapshot.metadata.clone(),
            data: input.data().clone(),
        };
        self.owners
            .get_mut(&owner)
            .expect("checked owner")
            .rates
            .send(now)?;
        self.last_mono = now.mono_ms;
        Ok(prepared)
    }
    /// 実queueから取り出すたびに、同じModel lock内でこの検査を行う。
    pub fn current_send(&self, prepared: &PreparedSend, now: Now) -> Result<()> {
        let current = self.observe(prepared.metadata.target, now)?;
        if current.metadata.owner.id() != prepared.metadata.owner.id() {
            return Err(Error::NotFound);
        }
        if current.metadata.format != Format::ScriptHtml {
            return Err(Error::Unsupported);
        }
        Ok(())
    }
    /// grant/prepared frameの検査は実接続側が行い、ここでは現在の面へ固定する。
    pub fn prepare_action(
        &self,
        target: Target,
        operation_id: Id,
        action: Action,
        now: Now,
    ) -> Result<PreparedAction> {
        let current = self.observe(target, now)?;
        Ok(PreparedAction {
            metadata: current.metadata,
            operation_id,
            action,
        })
    }
    /// 呼出側がModel lockを保持したまま実transport受付を最大一回行う。
    pub fn with_current_action<T>(
        &self,
        owner: Id,
        target: Target,
        now: Now,
        send: impl FnOnce() -> T,
    ) -> Result<T> {
        if !self.owners.contains_key(&owner) {
            return Err(Error::NotFound);
        }
        let current = self.observe(target, now)?;
        if current.metadata.owner.id() != owner {
            return Err(Error::NotFound);
        }
        Ok(send())
    }
    pub fn close_owner(&mut self, owner: Id, now: Now) -> Result<Vec<Closed>> {
        let closed = self.remove_where(now, ClosedReason::RunStopped, |e| {
            e.snapshot.metadata.owner.id() == owner
        })?;
        self.owners.remove(&owner);
        Ok(closed)
    }
    pub fn close_owner_pane(&mut self, owner: Id, pane: Id, now: Now) -> Result<Vec<Closed>> {
        self.remove_where(now, ClosedReason::OutOfScope, |e| {
            e.snapshot.metadata.owner.id() == owner && e.snapshot.metadata.target.pane() == pane
        })
    }
    pub fn close_missing_panes(&mut self, panes: &BTreeSet<Id>, now: Now) -> Result<Vec<Closed>> {
        self.remove_where(now, ClosedReason::PaneClosed, |e| {
            !panes.contains(&e.snapshot.metadata.target.pane())
        })
    }
    pub fn set_script_policy(&mut self, enabled: bool, now: Now) -> Result<Vec<Closed>> {
        self.time(now)?;
        let closed = if enabled {
            Vec::new()
        } else {
            self.remove_where(now, ClosedReason::ScriptDisabled, |e| {
                e.snapshot.metadata.format == Format::ScriptHtml
            })?
        };
        self.script_html = enabled;
        self.last_mono = now.mono_ms;
        Ok(closed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use serde_json::json;

    fn set(pane: Id) -> Set {
        let Command::Set(value) = Command::from_value(
            "display.set",
            Some(&json!({
                "paneId":pane,"name":"x","kind":"panel","format":"text","content":"kept"
            })),
        )
        .unwrap() else {
            unreachable!()
        };
        value
    }
    #[test]
    fn entropy_failure_and_current_id_collisions_are_non_destructive() {
        let mut model = Model::new(Id::new().unwrap());
        let run = Id::new().unwrap();
        model
            .register_owner(Owner::new(run, "test", Scope::User, false).unwrap())
            .unwrap();
        let pane = Id::new().unwrap();
        let now = Now::new(0, 0).unwrap();
        assert_eq!(
            model
                .set_using(run, set(pane), now, &mut || Err(Error::Entropy))
                .unwrap_err(),
            Error::Entropy
        );
        let same = Id::new().unwrap();
        assert_eq!(
            model
                .set_using(run, set(pane), now, &mut || Ok(same))
                .unwrap_err(),
            Error::Entropy
        );
        assert_eq!(model.usage().displays, 0);
        let first = model.set(run, set(pane), now).unwrap();
        for collision in [first.target().version(), first.target().id()] {
            assert_eq!(
                model
                    .set_using(run, set(pane), now, &mut || Ok(collision))
                    .unwrap_err(),
                Error::Entropy
            );
        }
        let mut calls = 0;
        assert_eq!(
            model
                .set_using(run, set(Id::new().unwrap()), now, &mut || {
                    calls += 1;
                    if calls == 1 {
                        Id::new()
                    } else {
                        Ok(first.target().id())
                    }
                })
                .unwrap_err(),
            Error::Entropy
        );
        assert_eq!(calls, 2);
        assert_eq!(model.usage().displays, 1);
        assert_eq!(
            model
                .observe(first.target(), now)
                .unwrap()
                .content()
                .as_str(),
            "kept"
        );
    }
}
