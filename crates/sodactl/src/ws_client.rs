//! Open the current authenticated management WebSocket for the CLI.
use crate::{Failure, client};
use reqwest::{RequestBuilder, StatusCode, Upgraded, header};
pub(super) use sodashitsu_management_client::{CallError, Method};
use sodashitsu_management_client::{PROTOCOL, accepted_upgrade, before_deadline};
use std::{
    ops::{Deref, DerefMut},
    time::Duration,
};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::handshake::client::generate_key;

const OPEN_TIME: Duration = Duration::from_secs(10);

pub(super) struct Socket(sodashitsu_management_client::Socket<Upgraded>);

impl Socket {
    pub(super) fn into_transport(self) -> sodashitsu_management_client::Socket<Upgraded> {
        self.0
    }

    pub(super) async fn connect(request: RequestBuilder, origin: &str) -> Result<Self, Failure> {
        let deadline = Instant::now() + OPEN_TIME;
        before_deadline(deadline, async {
            let key = generate_key();
            let response = request
                .header(header::ORIGIN, origin)
                .header(header::CONNECTION, "Upgrade")
                .header(header::UPGRADE, "websocket")
                .header(header::SEC_WEBSOCKET_VERSION, "13")
                .header(header::SEC_WEBSOCKET_PROTOCOL, PROTOCOL)
                .header(header::SEC_WEBSOCKET_KEY, &key)
                .send()
                .await
                .map_err(|_| client::network())?;
            if response.status() == StatusCode::UNAUTHORIZED {
                return Err(client::unauthorized());
            }
            if response.status() != StatusCode::SWITCHING_PROTOCOLS
                || !accepted_upgrade(response.headers(), &key)
            {
                return Err(client::network());
            }
            let io = response.upgrade().await.map_err(|_| client::network())?;
            sodashitsu_management_client::Socket::from_upgraded(io, deadline)
                .await
                .map(Self)
                .map_err(|_| client::network())
        })
        .await
        .ok_or_else(client::network)?
    }
}

impl Deref for Socket {
    type Target = sodashitsu_management_client::Socket<Upgraded>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Socket {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

#[cfg(test)]
pub(super) mod tests;
