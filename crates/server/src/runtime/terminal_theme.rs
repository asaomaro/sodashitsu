//! Per-connection terminal query colors; no authority is inferred from a color report.
use serde::Deserialize;
use sodashitsu_terminal::{Appearance, Palette, QueryContext, Rgb};
use std::{collections::BTreeMap, sync::Mutex};
use tokio::sync::watch;
use uuid::Uuid;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ThemeAppearance {
    Dark,
    Light,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ThemeRequest {
    pub appearance: ThemeAppearance,
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub cursor: [u8; 3],
    pub ansi: [[u8; 3]; 16],
    pub fit_suppressed: bool,
}
impl ThemeRequest {
    fn context(&self) -> QueryContext {
        fn rgb([r, g, b]: [u8; 3]) -> Rgb {
            Rgb { r, g, b }
        }
        let mut palette = Palette::default();
        palette.foreground = rgb(self.foreground);
        palette.background = rgb(self.background);
        palette.cursor = rgb(self.cursor);
        for (out, color) in palette.ansi.iter_mut().zip(self.ansi) {
            *out = rgb(color);
        }
        QueryContext {
            palette,
            appearance: Some(match self.appearance {
                ThemeAppearance::Dark => Appearance::Dark,
                ThemeAppearance::Light => Appearance::Light,
            }),
            cell_pixels: None,
        }
    }
}
#[derive(Default)]
struct View {
    run: Uuid,
    epoch: u64,
    resize: Option<(u64, Uuid)>,
}
#[derive(Default)]
struct Entry {
    theme: Option<ThemeRequest>,
    activity: u64,
    views: BTreeMap<Uuid, View>,
}
#[derive(Default)]
struct State {
    serial: u64,
    entries: BTreeMap<Uuid, Entry>,
    runs: BTreeMap<Uuid, Uuid>,
    pane_tabs: BTreeMap<Uuid, Uuid>,
}
pub(super) struct Registry {
    state: Mutex<State>,
    changed: watch::Sender<()>,
}
#[derive(Clone, Copy)]
pub(super) struct ResizeTicket {
    connection: Uuid,
    pane: Uuid,
    run: Uuid,
    epoch: u64,
    tab: Uuid,
}
impl Registry {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State::default()),
            changed: watch::channel(()).0,
        }
    }
    pub fn changed(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }
    fn change(&self, f: impl FnOnce(&mut State)) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut state);
        drop(state);
        self.changed.send_replace(());
    }
    fn next(state: &mut State) -> u64 {
        state.serial = state.serial.saturating_add(1);
        state.serial
    }
    pub fn register(&self, id: Uuid) {
        self.change(|state| {
            let serial = Self::next(state);
            state.entries.entry(id).or_default().activity = serial;
        });
    }
    pub fn set(&self, id: Uuid, theme: ThemeRequest) {
        self.change(|state| {
            let serial = Self::next(state);
            let entry = state.entries.entry(id).or_default();
            if theme.fit_suppressed {
                for view in entry.views.values_mut() {
                    view.resize = None;
                    view.epoch = serial;
                }
            }
            entry.theme = Some(theme);
        });
    }
    pub fn activity(&self, id: Uuid) {
        self.change(|state| {
            let serial = Self::next(state);
            if let Some(entry) = state.entries.get_mut(&id) {
                entry.activity = serial;
            }
        });
    }
    pub fn subscribe(&self, id: Uuid, pane: Uuid, run: Uuid) {
        self.change(|state| {
            let serial = Self::next(state);
            let entry = state.entries.entry(id).or_default();
            entry.activity = serial;
            entry.views.insert(
                pane,
                View {
                    run,
                    epoch: serial,
                    resize: None,
                },
            );
        });
    }
    pub fn unsubscribe(&self, id: Uuid, pane: Option<Uuid>) {
        self.change(|state| {
            if let Some(entry) = state.entries.get_mut(&id) {
                if let Some(pane) = pane {
                    entry.views.remove(&pane);
                } else {
                    entry.views.clear();
                }
            }
        });
    }
    pub fn start_run(&self, pane: Uuid, run: Uuid) {
        self.change(|state| {
            state.runs.insert(pane, run);
        });
    }
    pub fn end_run(&self, pane: Uuid, run: Uuid) {
        self.change(|state| {
            if state.runs.get(&pane) == Some(&run) {
                state.runs.remove(&pane);
            }
        });
    }
    pub fn remove(&self, id: Uuid) {
        self.change(|state| {
            state.entries.remove(&id);
        });
    }
    pub fn ticket(&self, id: Uuid, pane: Uuid, run: Uuid, tab: Uuid) -> Option<ResizeTicket> {
        let state = self.state.lock().ok()?;
        let entry = state.entries.get(&id)?;
        if entry
            .theme
            .as_ref()
            .is_some_and(|theme| theme.fit_suppressed)
        {
            return None;
        }
        let view = entry.views.get(&pane)?;
        (view.run == run).then_some(ResizeTicket {
            connection: id,
            pane,
            run,
            epoch: view.epoch,
            tab,
        })
    }
    pub fn resized(&self, ticket: ResizeTicket) {
        self.change(|state| {
            if state.pane_tabs.get(&ticket.pane) != Some(&ticket.tab) {
                return;
            }
            let serial = Self::next(state);
            if let Some(entry) = state.entries.get_mut(&ticket.connection)
                && entry
                    .theme
                    .as_ref()
                    .is_none_or(|theme| !theme.fit_suppressed)
                && let Some(view) = entry.views.get_mut(&ticket.pane)
                && view.run == ticket.run
                && view.epoch == ticket.epoch
            {
                view.resize = Some((serial, ticket.tab));
                entry.activity = serial;
            }
        });
    }
    pub fn reconcile_tabs(&self, pane_tabs: &BTreeMap<Uuid, Uuid>) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let moved: Vec<_> = state
            .pane_tabs
            .iter()
            .filter_map(|(&pane, old)| (pane_tabs.get(&pane) != Some(old)).then_some(pane))
            .collect();
        if moved.is_empty() {
            state.pane_tabs = pane_tabs.clone();
            return;
        }
        let serial = Self::next(&mut state);
        for entry in state.entries.values_mut() {
            for pane in &moved {
                if let Some(view) = entry.views.get_mut(pane) {
                    view.resize = None;
                    view.epoch = serial;
                }
            }
        }
        state.pane_tabs = pane_tabs.clone();
        drop(state);
        self.changed.send_replace(());
    }
    /// `valid` checks the actual connection and its ordinary-session lifetime.
    pub fn resolve(
        &self,
        tab_id: Option<Uuid>,
        tab: &[Uuid],
        valid: impl Fn(Uuid) -> bool,
    ) -> QueryContext {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut resize = None::<(u64, &ThemeRequest)>;
        let mut visible = None::<(u64, &ThemeRequest)>;
        let mut recent = None::<(u64, &ThemeRequest)>;
        for (&id, entry) in &state.entries {
            let Some(theme) = &entry.theme else {
                continue;
            };
            if !valid(id) {
                continue;
            }
            if recent.is_none_or(|(rank, _)| entry.activity > rank) {
                recent = Some((entry.activity, theme));
            }
            for (&pane, view) in &entry.views {
                if !tab.contains(&pane) || state.runs.get(&pane) != Some(&view.run) {
                    continue;
                }
                if visible.is_none_or(|(rank, _)| entry.activity > rank) {
                    visible = Some((entry.activity, theme));
                }
                if !theme.fit_suppressed
                    && let Some((rank, owner_tab)) = view.resize
                    && Some(owner_tab) == tab_id
                    && resize.is_none_or(|(old, _)| rank > old)
                {
                    resize = Some((rank, theme));
                }
            }
        }
        resize.or(visible).or(recent).map_or_else(
            || QueryContext {
                appearance: Some(Appearance::Dark),
                ..QueryContext::default()
            },
            |(_, theme)| theme.context(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn theme(value: u8, suppressed: bool) -> ThemeRequest {
        ThemeRequest {
            appearance: if value == 1 {
                ThemeAppearance::Dark
            } else {
                ThemeAppearance::Light
            },
            foreground: [value; 3],
            background: [value; 3],
            cursor: [value; 3],
            ansi: [[value; 3]; 16],
            fit_suppressed: suppressed,
        }
    }
    #[test]
    fn current_resize_then_viewer_then_recent_and_stale_resize_never_revives() {
        let registry = Registry::new();
        let (a, b, p, q, ra, rb) = (
            Uuid::from_u128(1),
            Uuid::from_u128(2),
            Uuid::from_u128(3),
            Uuid::from_u128(4),
            Uuid::from_u128(5),
            Uuid::from_u128(6),
        );
        registry.set(a, theme(1, false));
        registry.set(b, theme(2, false));
        registry.start_run(p, ra);
        registry.start_run(q, rb);
        registry.subscribe(a, p, ra);
        registry.subscribe(b, q, rb);
        registry.reconcile_tabs(&[(p, p), (q, p)].into_iter().collect());
        let ticket = registry.ticket(a, p, ra, p).unwrap();
        registry.resized(ticket);
        let resolve = || registry.resolve(Some(p), &[p, q], |_| true);
        assert_eq!(resolve().palette.foreground.r, 1);
        registry.set(b, theme(3, false));
        assert_eq!(resolve().palette.foreground.r, 1);
        registry.activity(b);
        registry.set(a, theme(1, true));
        assert_eq!(resolve().palette.foreground.r, 3);
        registry.set(a, theme(1, false));
        registry.resized(ticket);
        assert_eq!(
            resolve().palette.foreground.r,
            3,
            "old resize must not restore ownership"
        );
        let fresh = registry.ticket(a, p, ra, p).unwrap();
        registry.resized(fresh);
        assert_eq!(resolve().palette.foreground.r, 1);
        registry.reconcile_tabs(&[(p, q), (q, p)].into_iter().collect());
        assert_eq!(resolve().palette.foreground.r, 1); // latest visible user, no resize remains
        registry.resized(fresh); // an old completion cannot cross a tab move
        registry.activity(b);
        assert_eq!(resolve().palette.foreground.r, 3);
        registry.unsubscribe(a, Some(p));
        registry.subscribe(a, p, ra);
        registry.resized(fresh);
        assert_eq!(resolve().palette.foreground.r, 1); // a is now the most recent visible user
        registry.activity(b);
        assert_eq!(resolve().palette.foreground.r, 3);
        registry.end_run(q, rb);
        registry.unsubscribe(a, None);
        assert_eq!(
            registry
                .resolve(Some(p), &[p, q], |id| id != b)
                .palette
                .foreground
                .r,
            1
        );
        registry.remove(a);
        registry.remove(b);
        assert_eq!(resolve().appearance, Some(Appearance::Dark));
        assert_eq!(resolve().palette.ansi[16], Palette::default().ansi[16]);
    }
    #[test]
    fn request_requires_fixed_colors_and_rejects_unknown_fields() {
        let valid = serde_json::json!({"appearance":"dark","foreground":[1,2,3],"background":[4,5,6],"cursor":[7,8,9],"ansi":vec![[0,0,0];16],"fit_suppressed":false});
        assert!(serde_json::from_value::<ThemeRequest>(valid.clone()).is_ok());
        let mut extra = valid.clone();
        extra["extra"] = serde_json::json!(true);
        assert!(serde_json::from_value::<ThemeRequest>(extra).is_err());
        let mut bad = valid;
        bad["ansi"] = serde_json::json!([[1, 2, 3]]);
        assert!(serde_json::from_value::<ThemeRequest>(bad).is_err());
    }
    #[cfg(target_os = "linux")]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_normal_websocket_sets_validated_theme_and_disconnect_retires_it() {
        use futures_util::{SinkExt, StreamExt};
        use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
        let fixture = crate::runtime::http::AgentHttpFixture::new().await;
        let mut handshake = format!("ws://{}/api/v1/ws", fixture.server.address())
            .into_client_request()
            .unwrap();
        for (name, value) in [
            ("cookie", fixture.cookie.as_str()),
            ("origin", fixture.server.url().as_str()),
            ("sec-websocket-protocol", "soda.v1"),
        ] {
            handshake.headers_mut().insert(name, value.parse().unwrap());
        }
        let (mut socket, _) = tokio_tungstenite::connect_async(handshake).await.unwrap();
        let welcome = socket.next().await.unwrap().unwrap();
        let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
        let id = Uuid::parse_str(welcome["connection_id"].as_str().unwrap()).unwrap();
        let params = serde_json::json!({"appearance":"light","foreground":[1,2,3],"background":[4,5,6],"cursor":[7,8,9],"ansi":vec![[11,12,13];16],"fit_suppressed":false});
        socket
            .send(Message::Text(
                serde_json::json!({"id":1,"method":"terminal_theme","params":params})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
        let reply = socket.next().await.unwrap().unwrap();
        let reply: serde_json::Value = serde_json::from_str(reply.to_text().unwrap()).unwrap();
        assert_eq!(reply["id"], 1);
        assert_eq!(
            fixture
                .server
                .shared
                .clients
                .themes
                .resolve(None, &[], |candidate| candidate == id)
                .palette
                .foreground
                .r,
            1
        );
        drop(socket);
        tokio::time::timeout(std::time::Duration::from_secs(4), async {
            loop {
                if fixture
                    .server
                    .shared
                    .clients
                    .themes
                    .resolve(None, &[], |candidate| candidate == id)
                    .palette
                    .foreground
                    == Palette::default().foreground
                {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        fixture.finish().await;
    }

    #[cfg(target_os = "linux")]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancelled_http_resize_is_owned_and_unsubscribe_blocks_old_priority() {
        use crate::runtime::panes::Operation;
        use futures_util::{SinkExt, StreamExt};
        use sodashitsu_domain::Edit;
        use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
        let fixture = crate::runtime::http::AgentHttpFixture::new().await;
        let mut handshake = format!("ws://{}/api/v1/ws", fixture.server.address())
            .into_client_request()
            .unwrap();
        for (name, value) in [
            ("cookie", fixture.cookie.as_str()),
            ("origin", fixture.server.url().as_str()),
            ("sec-websocket-protocol", "soda.v1"),
        ] {
            handshake.headers_mut().insert(name, value.parse().unwrap());
        }
        let (mut socket, _) = tokio_tungstenite::connect_async(handshake).await.unwrap();
        let welcome = socket.next().await.unwrap().unwrap();
        let welcome: serde_json::Value = serde_json::from_str(welcome.to_text().unwrap()).unwrap();
        let id = Uuid::parse_str(welcome["connection_id"].as_str().unwrap()).unwrap();
        let params = serde_json::json!({"appearance":"light","foreground":[1,2,3],"background":[4,5,6],"cursor":[7,8,9],"ansi":vec![[11,12,13];16],"fit_suppressed":false});
        socket
            .send(Message::Text(
                serde_json::json!({"id":1,"method":"terminal_theme","params":params})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
        socket.send(Message::Text(serde_json::json!({"id":2,"method":"pane_subscribe","params":{"pane_id":fixture.pane,"run_id":fixture.run}}).to_string().into())).await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(4), async {
            loop {
                let frame = socket.next().await.unwrap().unwrap();
                if frame
                    .to_text()
                    .ok()
                    .and_then(|v| serde_json::from_str::<serde_json::Value>(v).ok())
                    .is_some_and(|v| v["id"] == 2 && v.get("result").is_some())
                {
                    break;
                }
            }
        })
        .await
        .unwrap();
        let (entered, release) = fixture.server.shared.files.pause_next_domain_prepared();
        let hub = fixture.server.shared.panes.clone();
        let secret = fixture.secret();
        let workspace = fixture.workspace;
        let edit = tokio::spawn(async move {
            hub.call(
                secret,
                Operation::Edit(Edit::RenameWorkspace {
                    workspace_id: workspace,
                    label: "gate".into(),
                }),
            )
            .await
        });
        tokio::time::timeout(std::time::Duration::from_secs(4), entered)
            .await
            .unwrap()
            .unwrap();
        let before = fixture.server.shared.panes.queued_capacity_for_test();
        let client = fixture.client.clone();
        let url = format!(
            "{}/api/v1/panes/{}/resize",
            fixture.server.url(),
            fixture.pane
        );
        let cookie = fixture.cookie.clone();
        let run = fixture.run;
        let request = tokio::spawn(async move {
            client
                .post(url)
                .header("cookie", cookie)
                .header("soda-connection-id", id.to_string())
                .header("soda-run-id", run.to_string())
                .json(
                    &serde_json::json!({"cols":91,"rows":33,"pixel_width":910,"pixel_height":660}),
                )
                .send()
                .await
        });
        tokio::time::timeout(std::time::Duration::from_secs(4), async {
            while fixture.server.shared.panes.queued_capacity_for_test() >= before {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        request.abort();
        let _ = request.await;
        socket.send(Message::Text(serde_json::json!({"id":3,"method":"pane_unsubscribe","params":{"pane_id":fixture.pane}}).to_string().into())).await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(4), async {
            loop {
                let frame = socket.next().await.unwrap().unwrap();
                if frame
                    .to_text()
                    .ok()
                    .and_then(|v| serde_json::from_str::<serde_json::Value>(v).ok())
                    .is_some_and(|v| v["id"] == 3 && v.get("result").is_some())
                {
                    break;
                }
            }
        })
        .await
        .unwrap();
        release.send(()).unwrap();
        edit.await.unwrap().unwrap();
        let snapshot = fixture
            .server
            .shared
            .panes
            .call(fixture.secret(), Operation::Info(fixture.pane))
            .await
            .unwrap();
        assert_eq!(snapshot["terminal"]["cols"], 91);
        assert!(
            fixture
                .server
                .shared
                .clients
                .themes
                .ticket(
                    id,
                    fixture.pane,
                    fixture.run,
                    fixture
                        .server
                        .shared
                        .panes
                        .source()
                        .current()
                        .unwrap()
                        .snapshot()
                        .workspaces[0]
                        .tabs[0]
                        .id
                )
                .is_none()
        );
        drop(socket);
        fixture.finish().await;
    }
}
