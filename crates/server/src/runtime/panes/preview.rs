//! Preview candidates and viewer permissions are scoped to current runs.
use crate::runtime::bridge::realm::WeakActor;
use sodashitsu_protocol::web_preview::{
    App, Command, Failure, PANE_APPS, Registration, Reply, Selection, State, Target,
    viewers::Request as ViewerRequest,
};
use std::time::Instant;
use uuid::Uuid;

const SERVER_APPS: usize = 32;

mod viewers;

pub(in crate::runtime) struct Pending {
    pub(in crate::runtime) run: super::BindingRun,
    pub(in crate::runtime) result: Result<Reply, Failure>,
}

pub(in crate::runtime) enum Action {
    Candidate(Command),
    Viewer(ViewerRequest),
}

pub(super) struct ViewerOwner {
    cancelled: tokio::sync::watch::Receiver<bool>,
    actor: Option<WeakActor>,
}

impl ViewerOwner {
    pub(super) fn capture(
        connection: &super::ConnectionGrant,
        actor: Option<WeakActor>,
    ) -> crate::runtime::Result<Self> {
        Ok(Self {
            cancelled: connection.cancellation()?,
            actor,
        })
    }

    fn current(&self) -> bool {
        let connected = self.cancelled.has_changed().is_ok() && !*self.cancelled.borrow();
        connected && self.actor.as_ref().is_none_or(WeakActor::current)
    }
}

pub(in crate::runtime) struct WsCommand {
    pub(in crate::runtime) admission: std::sync::Arc<crate::runtime::lifecycle::RunSendGate>,
    pub(in crate::runtime) target: Target,
    pub(in crate::runtime) command: Action,
    pub(in crate::runtime) scope: std::sync::Arc<super::BindingScope>,
    pub(in crate::runtime) connection: super::ConnectionGrant,
    pub(in crate::runtime) attachment: Option<crate::runtime::bridge::realm::WeakActor>,
    pub(in crate::runtime) deadline: std::time::Instant,
}

pub(super) type WsResult = crate::runtime::agents::Result<Result<Reply, Failure>>;

pub(super) struct Registry {
    management_port: u16,
    apps: Vec<App>,
    viewers: viewers::Viewers<ViewerOwner>,
}

impl Registry {
    pub(super) fn new(management_port: u16) -> Self {
        Self {
            management_port,
            apps: Vec::new(),
            viewers: viewers::Viewers::default(),
        }
    }

    pub(super) fn apply(&mut self, target: Target, command: Command) -> Result<Reply, Failure> {
        match command {
            Command::Register(request) => self.register(target, request).map(Reply::App),
            Command::List => Ok(Reply::List(self.for_target(target).cloned().collect())),
            Command::Viewers => Ok(Reply::Viewers(self.viewers.list(Instant::now(), target))),
            Command::Stop(selection) => {
                let index = self.select(target, selection)?;
                let generation = new_id()?;
                let app = &mut self.apps[index];
                app.generation = generation;
                app.state = State::Stopped;
                Ok(Reply::App(app.clone()))
            }
            Command::Remove(selection) => {
                let index = self.select(target, selection)?;
                self.apps.remove(index);
                Ok(Reply::Removed(selection.id))
            }
        }
    }

    pub(super) fn apply_viewer(
        &mut self,
        owner_id: Uuid,
        owner: ViewerOwner,
        request: ViewerRequest,
    ) -> Result<Reply, Failure> {
        self.viewers
            .apply(Instant::now(), owner_id, owner, request)
            .map(Reply::Viewer)
    }

    pub(super) fn retain_viewers(&mut self, mut current: impl FnMut(Target) -> bool) {
        self.viewers
            .retain_current(Instant::now(), |target, owner| {
                current(target) && owner.current()
            });
    }

    pub(super) fn retain_current(&mut self, mut current: impl FnMut(Target) -> bool) {
        self.apps.retain(|app| current(app.target));
    }

    fn for_target(&self, target: Target) -> impl Iterator<Item = &App> {
        self.apps.iter().filter(move |app| app.target == target)
    }

    fn register(&mut self, target: Target, request: Registration) -> Result<App, Failure> {
        if request.port.get() == self.management_port {
            return Err(Failure::Invalid);
        }
        let index = self
            .apps
            .iter()
            .position(|app| app.target == target && app.name == request.name);
        let id = if let Some(index) = index {
            if !request.replace {
                return Err(Failure::NameExists);
            }
            self.apps[index].id
        } else {
            if self.apps.len() >= SERVER_APPS || self.for_target(target).count() >= PANE_APPS {
                return Err(Failure::Capacity);
            }
            new_id()?
        };
        let app = App {
            id,
            generation: new_id()?,
            target,
            name: request.name,
            port: request.port,
            state: State::Registered,
        };
        if let Some(index) = index {
            self.apps[index] = app.clone();
        } else {
            self.apps.push(app.clone());
        }
        Ok(app)
    }

    fn select(&self, target: Target, selection: Selection) -> Result<usize, Failure> {
        let index = self
            .apps
            .iter()
            .position(|app| app.target == target && app.id == selection.id)
            .ok_or(Failure::NotFound)?;
        if self.apps[index].generation != selection.expected_generation {
            return Err(Failure::Changed);
        }
        Ok(index)
    }
}

fn new_id() -> Result<Uuid, Failure> {
    sodashitsu_domain::new_id().map_err(|_| Failure::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::web_preview::Name;
    use std::num::NonZeroU16;

    const ADMIN: u16 = 8221;

    fn target(index: u128) -> Target {
        Target {
            workspace_id: Uuid::from_u128(index),
            pane_id: Uuid::from_u128(index + 32),
            run_id: Uuid::from_u128(index + 64),
        }
    }

    fn registration(name: &str, port: u16, replace: bool) -> Command {
        Command::Register(Registration {
            name: Name::parse(name).unwrap(),
            port: NonZeroU16::new(port).unwrap(),
            replace,
        })
    }

    fn app(reply: Reply) -> App {
        let Reply::App(app) = reply else {
            panic!("expected a preview app")
        };
        app
    }

    fn listed(registry: &mut Registry, target: Target) -> Vec<App> {
        let Reply::List(apps) = registry.apply(target, Command::List).unwrap() else {
            panic!("expected registered apps")
        };
        apps
    }

    fn selection(app: &App) -> Selection {
        Selection {
            id: app.id,
            expected_generation: app.generation,
        }
    }

    #[test]
    fn preview_replace_stop_and_remove_advance_or_check_the_generation() {
        let mut registry = Registry::new(ADMIN);
        let current = target(1);
        assert_eq!(
            registry
                .apply(current, registration("admin", ADMIN, false))
                .unwrap_err(),
            Failure::Invalid,
        );
        let first = app(registry
            .apply(current, registration(" Web ", 1, false))
            .unwrap());
        assert_ne!(first.id, first.generation);
        assert_eq!(
            registry
                .apply(current, registration("Web", 2, false))
                .unwrap_err(),
            Failure::NameExists,
        );
        let lower = app(registry
            .apply(current, registration("web", 2, false))
            .unwrap());
        assert_ne!(first.id, lower.id);
        assert_eq!(
            registry
                .apply(target(2), Command::Remove(selection(&first)))
                .unwrap_err(),
            Failure::NotFound,
        );
        let replaced = app(registry
            .apply(current, registration("Web", u16::MAX, true))
            .unwrap());
        assert_eq!(first.id, replaced.id);
        assert_ne!(first.generation, replaced.generation);
        assert_eq!(replaced.port.get(), u16::MAX);
        for command in [
            Command::Stop(selection(&first)),
            Command::Remove(selection(&first)),
        ] {
            assert_eq!(
                registry.apply(current, command).unwrap_err(),
                Failure::Changed
            );
        }
        assert_eq!(
            listed(&mut registry, current),
            [replaced.clone(), lower.clone()]
        );
        let stopped = app(registry
            .apply(current, Command::Stop(selection(&replaced)))
            .unwrap());
        assert_eq!(stopped.state, State::Stopped);
        assert_ne!(stopped.generation, replaced.generation);
        let repeated = app(registry
            .apply(current, Command::Stop(selection(&stopped)))
            .unwrap());
        assert_eq!(repeated.state, State::Stopped);
        assert_ne!(repeated.generation, stopped.generation);
        let restored = app(registry
            .apply(current, registration("Web", 3, true))
            .unwrap());
        assert_eq!(restored.state, State::Registered);
        assert_eq!(restored.id, first.id);
        assert_ne!(restored.generation, repeated.generation);
        assert!(matches!(
            registry.apply(current, Command::Remove(selection(&restored))),
            Ok(Reply::Removed(id)) if id == first.id
        ));
        assert_eq!(listed(&mut registry, current), [lower]);
    }

    #[test]
    fn preview_caps_pane_and_server_independently_and_releases_only_owned_slots() {
        let mut registry = Registry::new(ADMIN);
        for index in 1..=4 {
            let pane = target(index);
            for app_index in 1..=PANE_APPS {
                let command = registration(&format!("app {app_index}"), 1, false);
                registry.apply(pane, command).unwrap();
            }
            if index == 1 {
                assert_eq!(
                    registry
                        .apply(pane, registration("ninth", 9, false))
                        .unwrap_err(),
                    Failure::Capacity,
                );
            }
        }
        let fifth = target(5);
        assert_eq!(
            registry
                .apply(fifth, registration("server overflow", 1, false))
                .unwrap_err(),
            Failure::Capacity,
        );
        let first = target(1);
        let replaced = app(registry
            .apply(first, registration("app 1", 13, true))
            .unwrap());
        let stopped = app(registry
            .apply(first, Command::Stop(selection(&replaced)))
            .unwrap());
        assert_eq!(listed(&mut registry, first).len(), PANE_APPS);
        assert_eq!(
            registry
                .apply(fifth, registration("still full", 1, false))
                .unwrap_err(),
            Failure::Capacity,
        );
        registry
            .apply(first, Command::Remove(selection(&stopped)))
            .unwrap();
        registry
            .apply(fifth, registration("reused spot", 1, false))
            .unwrap();
        assert_eq!(listed(&mut registry, first).len(), 7);
        let retired = target(2);
        registry.retain_current(|app| app != retired);
        assert!(listed(&mut registry, retired).is_empty());
        assert_eq!(listed(&mut registry, target(3)).len(), PANE_APPS);
        assert_eq!(listed(&mut registry, fifth).len(), 1);
    }
}
