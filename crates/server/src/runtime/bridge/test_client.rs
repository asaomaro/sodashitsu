//! Test-only actual endpoint attachment. No fake AuthService or peer factory.
use super::{endpoint, io, mux};
use crate::runtime::{Error, Result};
use sodashitsu_machines::{
    control::Control,
    wire::{Decoder, Encoder},
};
use std::path::PathBuf;
use uuid::Uuid;
type Attachment = (
    Uuid,
    Vec<String>,
    Uuid,
    mux::Handle,
    mux::Owner,
    tokio::sync::mpsc::Receiver<mux::Incoming>,
);

pub(in crate::runtime) async fn attach(path: PathBuf) -> Result<Attachment> {
    attach_with_io(path, |socket| Box::new(socket)).await
}

pub(in crate::runtime) async fn attach_with_io(
    path: PathBuf,
    wrap: impl FnOnce(tokio::net::UnixStream) -> io::BoxIo,
) -> Result<Attachment> {
    let located = endpoint::Located::read(path).await?;
    let mut socket = located.connect().await?;
    let expected = located.record.instance();
    let nonce = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
    let mut decoder = Decoder::new();
    let mut encoder = Encoder::new();
    let attach = Control::Attach {
        expected_instance_id: expected,
    };
    io::write(
        &mut socket,
        &mut encoder,
        attach.kind(),
        nonce,
        &attach.encode().map_err(|_| Error::Internal)?,
    )
    .await?;
    let hello = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        io::read(&mut socket, &mut decoder),
    )
    .await
    .map_err(|_| Error::Unavailable)??
    .ok_or(Error::Unavailable)?;
    if hello.channel_id() != nonce {
        return Err(Error::Unauthorized);
    }
    let Control::Hello {
        server_instance_id,
        capabilities,
    } = hello.control().map_err(|_| Error::InvalidInput)?
    else {
        return Err(Error::InvalidInput);
    };
    if server_instance_id != expected {
        return Err(Error::Unauthorized);
    }
    let (handle, owner, incoming) = mux::start(wrap(socket), nonce, decoder, encoder)?;
    Ok((expected, capabilities, nonce, handle, owner, incoming))
}

pub(in crate::runtime) fn count(server: &crate::runtime::ServerHandle) -> usize {
    server
        .shared
        .bridge_realms
        .get()
        .unwrap()
        .upgrade()
        .unwrap()
        .count_for_test()
}
pub(in crate::runtime) async fn detached(server: &crate::runtime::ServerHandle, realm: Uuid) {
    let realms = server
        .shared
        .bridge_realms
        .get()
        .unwrap()
        .upgrade()
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while !realms.detached_for_test(realm) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}
