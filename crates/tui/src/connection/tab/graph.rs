//! Graph reads and watch, owned by the existing tab-management socket.
use super::*;
use sodashitsu_protocol::graph::GraphScreen;

#[derive(Default)]
pub(crate) struct Channel {
    pub screen: Option<GraphScreen>,
    pub watch: Option<Uuid>,
    pub watch_pending: Option<u32>,
    pub read_pending: Option<u32>,
    pub unwatch_pending: Option<u32>,
    pub floor: u64,
    pub stale: bool,
    pub queued: bool,
    pub success: Option<Instant>,
    pub deadline: Option<Instant>,
    watch_deadline: Option<Instant>,
    unwatch_deadline: Option<Instant>,
    retired: Vec<u32>,
    unwatch_failed: bool,
    generation: u64,
    read_generation: u64,
}
impl Channel {
    fn state(&mut self, value: &serde_json::Value) -> bool {
        match value
            .as_object()
            .and_then(|v| v.get("kind"))
            .and_then(|v| v.as_str())
        {
            Some("current") if value.as_object().is_some_and(|v| v.len() == 2) => {
                let Some(revision) = value["revision"].as_u64().filter(|r| *r < (1 << 53)) else {
                    return false;
                };
                self.floor = self.floor.max(revision);
                if self
                    .screen
                    .as_ref()
                    .is_some_and(|s| s.revision < self.floor)
                {
                    self.stale = true;
                }
            }
            Some("unread" | "readback_required")
                if value.as_object().is_some_and(|v| v.len() == 1) =>
            {
                self.stale = true
            }
            _ => return false,
        }
        self.queued = true;
        self.generation = self.generation.wrapping_add(1);
        true
    }
    pub(super) fn reply(&mut self, id: u32, body: Option<&str>) -> bool {
        if self.watch_pending == Some(id) {
            self.watch_pending = None;
            self.watch_deadline = None;
            let value = body.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok());
            if let Some(v) = value.filter(|v| v.as_object().is_some_and(|m| m.len() == 2)) {
                self.watch = v["subscription_id"]
                    .as_str()
                    .and_then(sodashitsu_protocol::pane_invocation::parse_id);
                if self.watch.is_none() || !self.state(&v["state"]) {
                    self.watch = None;
                    self.stale = true;
                }
            } else {
                self.stale = true;
            }
            return true;
        }
        if self.read_pending == Some(id) {
            self.read_pending = None;
            self.deadline = None;
            let screen = body.and_then(|s| GraphScreen::decode(s.as_bytes()));
            if let Some(screen) = screen
                .filter(|s| s.revision >= self.floor && self.read_generation == self.generation)
            {
                self.screen = Some(screen);
                self.stale = false;
                self.success = Some(Instant::now());
            } else {
                self.stale = true;
            }
            return true;
        }
        if self.unwatch_pending == Some(id) {
            self.unwatch_pending = None;
            self.unwatch_deadline = None;
            self.watch = None;
            self.unwatch_failed = body
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                != Some(json!({"completed":true}));
            return true;
        }
        if let Some(index) = self.retired.iter().position(|retired| *retired == id) {
            self.retired.swap_remove(index);
            return true;
        }
        false
    }
    pub(super) fn changed(&mut self, text: &str) -> bool {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
            return false;
        };
        let Some(watch) = self.watch else {
            return false;
        };
        if value.as_object().is_none_or(|v| v.len() != 3)
            || value["subscription_id"]
                .as_str()
                .and_then(sodashitsu_protocol::pane_invocation::parse_id)
                != Some(watch)
        {
            return false;
        }
        self.state(&value["state"])
    }
    pub fn fresh(&self, now: Instant) -> bool {
        !self.stale
            && self.watch.is_some()
            && self
                .success
                .is_some_and(|at| now.saturating_duration_since(at) < Duration::from_secs(6))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn watch_coalesces_and_discards_a_read_older_than_the_notification() {
        let id = Uuid::from_u128(1);
        let mut channel = Channel {
            watch_pending: Some(10),
            stale: true,
            ..Channel::default()
        };
        assert!(channel.reply(
            10,
            Some(
                &json!({"subscription_id":id,"state":{"kind":"current","revision":2}}).to_string()
            )
        ));
        assert_eq!(channel.watch, Some(id));
        channel.queued = false;
        channel.read_pending = Some(11);
        channel.read_generation = channel.generation;
        assert!(channel.changed(&json!({"event":"graph_settings_changed","subscription_id":id,"state":{"kind":"current","revision":3}}).to_string()));
        let old =
            json!({"revision":2,"paused":false,"panes":[],"links":[],"origins":[]}).to_string();
        assert!(channel.reply(11, Some(&old)));
        assert!(channel.screen.is_none());
        assert!(channel.stale);
        assert!(channel.queued);
        channel.read_pending = Some(12);
        channel.read_generation = channel.generation;
        let current =
            json!({"revision":3,"paused":false,"panes":[],"links":[],"origins":[]}).to_string();
        assert!(channel.reply(12, Some(&current)));
        assert!(channel.fresh(Instant::now()));
        assert!(!channel.fresh(Instant::now() + Duration::from_secs(6)));
        assert!(!channel.reply(11, Some(&old)));
    }
}
impl TabConnection {
    pub(crate) async fn graph_watch(&mut self) -> Result<(), Error> {
        let id = self.request_id()?;
        let retired = std::mem::take(&mut self.graph.retired);
        self.graph = Channel {
            stale: true,
            watch_pending: Some(id),
            watch_deadline: Some(Instant::now() + REPLY_TIME),
            queued: true,
            retired,
            ..Channel::default()
        };
        self.send(json!({"id":id,"method":"graph_settings_watch"}))
            .await
    }
    pub(crate) async fn graph_refresh(&mut self) -> Result<(), Error> {
        self.graph.queued = true;
        if self.graph_active
            && self.graph.watch.is_none()
            && self.graph.watch_pending.is_none()
            && self.graph.unwatch_pending.is_none()
        {
            let id = self.request_id()?;
            self.graph.watch_pending = Some(id);
            self.graph.watch_deadline = Some(Instant::now() + REPLY_TIME);
            self.send(json!({"id":id,"method":"graph_settings_watch"}))
                .await?;
        }
        self.graph_progress().await
    }
    pub(crate) async fn graph_progress(&mut self) -> Result<(), Error> {
        if self.graph_active
            && self.graph.watch.is_some()
            && self.graph.read_pending.is_none()
            && self.graph.queued
        {
            let id = self.request_id()?;
            self.graph.queued = false;
            self.graph.read_pending = Some(id);
            self.graph.read_generation = self.graph.generation;
            self.graph.deadline = Some(Instant::now() + REPLY_TIME);
            self.send(json!({"id":id,"method":"graph_screen_read"}))
                .await?;
        }
        Ok(())
    }
    pub(crate) async fn graph_unwatch(&mut self) -> Result<(), Error> {
        if let Some(subscription) = self.graph.watch.take() {
            let id = self.request_id()?;
            self.graph.unwatch_pending = Some(id);
            self.graph.unwatch_deadline = Some(Instant::now() + REPLY_TIME);
            self.send(json!({"id":id,"method":"graph_settings_unwatch","params":{"subscription_id":subscription}})).await?;
        }
        Ok(())
    }
    pub(crate) fn graph_channel(&self) -> &Channel {
        &self.graph
    }
    pub(crate) fn graph_deadline(&self) -> Option<Instant> {
        [
            self.graph.deadline,
            self.graph.watch_deadline,
            self.graph.unwatch_deadline,
        ]
        .into_iter()
        .flatten()
        .min()
    }
    pub(crate) fn graph_expire(&mut self) -> Result<(), Error> {
        let now = Instant::now();
        if self.graph.unwatch_failed {
            return Err(Error::Transport);
        }
        // A lost watch/unwatch reply leaves its subscription ownership unknown.
        if self.graph.watch_deadline.is_some_and(|d| now >= d)
            || self.graph.unwatch_deadline.is_some_and(|d| now >= d)
        {
            return Err(Error::Transport);
        }
        if self.graph.deadline.is_some_and(|d| now >= d) {
            if self.graph.retired.len() >= 64 {
                return Err(Error::Transport);
            }
            if let Some(id) = self.graph.read_pending.take() {
                self.graph.retired.push(id);
            }
            self.graph.deadline = None;
            self.graph.stale = true;
        }
        Ok(())
    }
}
