//! Connection-owned, non-persistent custom-command terminals.
use super::{State, owner};
use crate::runtime::{
    Error, Result,
    custom_commands::{Definition, Service},
    lifecycle::ConnectionGrant,
};
use sodashitsu_protocol::custom_commands::Popup as Request;
use sodashitsu_pty::{Geometry, SpawnSpec};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    path::PathBuf,
    sync::Arc,
};
use uuid::Uuid;

pub(super) struct Popup {
    launch: Uuid,
    pane: Uuid,
    run: Uuid,
    grant: ConnectionGrant,
    handle: owner::Handle,
}

// Keep every accepted ID until the physical connection leaves, so a delayed
// close can never target a later run with the same ID.
fn reserve_launch(
    used: &mut BTreeMap<Uuid, BTreeSet<Uuid>>,
    connection: Uuid,
    launch: Uuid,
) -> Result<bool> {
    let first = !used.contains_key(&connection);
    let ids = used.entry(connection).or_default();
    if ids.contains(&launch) {
        return Err(Error::Conflict);
    }
    if ids.len() >= 1024 {
        return Err(Error::ResourceLimit);
    }
    ids.insert(launch);
    Ok(first)
}

impl State {
    pub(super) async fn run_popup(
        &mut self,
        request: Request,
        definition: Definition,
        revision: Uuid,
        cwd: PathBuf,
        environment: BTreeMap<OsString, OsString>,
        grant: ConnectionGrant,
        source: Option<super::super::BindingRun>,
        service: Arc<Service>,
    ) -> Result<serde_json::Value> {
        if request.launch_id.is_nil()
            || !(2..=500).contains(&request.cols)
            || !(2..=500).contains(&request.rows)
        {
            return Err(Error::InvalidInput);
        }
        if !grant.normal_session() {
            return Err(Error::Unauthorized);
        }
        if self.command_popups.contains_key(&grant.id()) {
            return Err(Error::Busy);
        }
        let cancellation = grant.cancellation()?;
        if reserve_launch(&mut self.popup_used, grant.id(), request.launch_id)? {
            let connection = grant.id();
            let mut watcher = cancellation.clone();
            self.popup_connections.spawn(async move {
                let _ = watcher.wait_for(|cancelled| *cancelled).await;
                connection
            });
        }
        let pane = Uuid::new_v4();
        let run = Uuid::new_v4();
        let geometry = Geometry {
            cols: request.cols,
            rows: request.rows,
            pixel_width: 0,
            pixel_height: 0,
        };
        let spec = SpawnSpec {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), definition.command.clone().into()],
            cwd,
            env: environment,
            geometry,
        };
        let mut cancellation = cancellation;
        let mut prepared =
            owner::prepare_start(self.spawns.clone(), self.render_budget.clone()).await?;
        self.clients.themes.activity(grant.id());
        prepared = prepared.with_theme(owner::ThemeBinding::new(
            self.clients.clone(),
            self.auth.clone(),
            self.source.clone(),
            pane,
            run,
        ))?;
        let check_grant = grant.clone();
        let check_id = definition.id.clone();
        let check_service = service.clone();
        let mut handle = prepared
            .activate_checked(spec, self.files.clone(), None, move || {
                if !check_grant.normal_session()
                    || source.as_ref().is_some_and(|source| !source.is_current())
                {
                    return Err(Error::Unauthorized);
                }
                check_service.resolve(revision, &check_id)?;
                Ok(())
            })
            .await?;
        // Once spawn has occurred, even a revoked connection must be stopped and reaped.
        if !grant.normal_session() {
            handle.stop();
            handle.finish().await?;
            return Err(Error::Unauthorized);
        }
        let mut completion = handle.completion();
        let connection = grant.id();
        let launch = request.launch_id;
        self.command_popups.insert(
            connection,
            Popup {
                launch,
                pane,
                run,
                grant,
                handle,
            },
        );
        self.popup_exits.spawn(async move {
            tokio::select! {
                _ = completion.wait_for(Option::is_some) => {},
                _ = cancellation.wait_for(|cancelled| *cancelled) => {},
            }
            (connection, launch, pane, run)
        });
        Ok(
            serde_json::json!({"kind":"popup","launch_id":launch,"pane_id":pane,"run_id":run,"cols":request.cols,"rows":request.rows}),
        )
    }

    pub(super) fn popup_matches(&self, grant: &ConnectionGrant, pane: Uuid, run: Uuid) -> bool {
        self.command_popups
            .get(&grant.id())
            .is_some_and(|popup| popup.pane == pane && popup.run == run && grant.normal_session())
    }

    pub(super) async fn popup_observe(
        &self,
        grant: &ConnectionGrant,
        pane: Uuid,
        run: Uuid,
    ) -> Result<super::super::render::Receiver> {
        if !self.popup_matches(grant, pane, run) {
            return Err(Error::NotFound);
        }
        self.command_popups
            .get(&grant.id())
            .ok_or(Error::NotFound)?
            .handle
            .observe()
            .await
    }

    pub(super) async fn popup_input(
        &self,
        grant: ConnectionGrant,
        pane: Uuid,
        run: Uuid,
        bytes: Vec<u8>,
    ) -> Result<usize> {
        if !self.popup_matches(&grant, pane, run) {
            return Err(Error::NotFound);
        }
        self.command_popups
            .get(&grant.id())
            .ok_or(Error::NotFound)?
            .handle
            .input(grant, bytes)
            .await
    }

    pub(super) async fn popup_close(
        &mut self,
        grant: &ConnectionGrant,
        launch: Uuid,
    ) -> Result<()> {
        if !grant.normal_session() {
            return Err(Error::Unauthorized);
        }
        if !self
            .command_popups
            .get(&grant.id())
            .is_some_and(|popup| popup.launch == launch)
        {
            return Err(Error::NotFound);
        }
        self.popup_retire(grant.id(), launch, None).await
    }

    pub(super) async fn popup_exited(
        &mut self,
        connection: Uuid,
        launch: Uuid,
        pane: Uuid,
        run: Uuid,
    ) -> Result<()> {
        self.popup_retire(connection, launch, Some((pane, run)))
            .await
    }

    async fn popup_retire(
        &mut self,
        connection: Uuid,
        launch: Uuid,
        expected: Option<(Uuid, Uuid)>,
    ) -> Result<()> {
        if !self.command_popups.get(&connection).is_some_and(|popup| {
            popup.launch == launch
                && expected.is_none_or(|(pane, run)| popup.pane == pane && popup.run == run)
        }) {
            return Ok(());
        }
        let mut popup = self
            .command_popups
            .remove(&connection)
            .ok_or(Error::Internal)?;
        popup.handle.stop();
        let result = popup.handle.finish().await;
        let exit_code = result
            .as_ref()
            .ok()
            .and_then(|final_pane| final_pane.exit.code);
        // Only the owning, still-current connection may receive the notice.
        let _ = popup.grant.publish(|| self.popup_notices.send((connection, serde_json::json!({"event":"custom_command_popup_closed","launch_id":launch,"pane_id":popup.pane,"run_id":popup.run,"exit_code":exit_code}))));
        let final_pane = result?;
        if !final_pane.owner_joined {
            return Err(Error::ShutdownIncomplete);
        }
        Ok(())
    }

    pub(super) async fn popup_owner_left(&mut self, connection: Uuid) -> Result<()> {
        let launch = self
            .command_popups
            .get(&connection)
            .map(|popup| popup.launch);
        let result = match launch {
            Some(launch) => self.popup_retire(connection, launch, None).await,
            None => Ok(()),
        };
        self.popup_used.remove(&connection);
        result
    }

    pub(super) async fn popup_shutdown(&mut self) -> Result<()> {
        for popup in self.command_popups.values() {
            popup.handle.stop();
        }
        let mut complete = true;
        while let Some((&connection, popup)) = self.command_popups.iter().next() {
            let launch = popup.launch;
            if self.popup_retire(connection, launch, None).await.is_err() {
                complete = false;
            }
        }
        self.popup_used.clear();
        if complete {
            Ok(())
        } else {
            Err(Error::ShutdownIncomplete)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_ids_are_unique_per_connection_and_bounded() {
        let mut used = BTreeMap::new();
        let first = Uuid::from_u128(1);
        let second = Uuid::from_u128(2);
        let launch = Uuid::from_u128(3);
        assert_eq!(reserve_launch(&mut used, first, launch), Ok(true));
        assert_eq!(
            reserve_launch(&mut used, first, launch),
            Err(Error::Conflict)
        );
        assert_eq!(reserve_launch(&mut used, second, launch), Ok(true));
        for id in 4..=1026 {
            assert_eq!(
                reserve_launch(&mut used, first, Uuid::from_u128(id)),
                Ok(false)
            );
        }
        assert_eq!(used[&first].len(), 1024);
        assert_eq!(
            reserve_launch(&mut used, first, Uuid::from_u128(1027)),
            Err(Error::ResourceLimit)
        );
        assert_eq!(
            reserve_launch(&mut used, first, launch),
            Err(Error::Conflict)
        );
        used.remove(&first);
        assert_eq!(reserve_launch(&mut used, first, launch), Ok(true));
    }
}
