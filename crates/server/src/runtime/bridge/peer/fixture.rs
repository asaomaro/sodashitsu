//! Actual kernel/root fixture for auth's internal tests, never a synthetic proof constructor.
use super::*;
use crate::{
    auth::{AuthService, RevocationSink, Secret},
    runtime::{
        bridge::endpoint::{self, Located, Published},
        lifecycle::{ClientLease, Clients},
        storage::StateFiles,
    },
};
use std::{os::unix::fs::DirBuilderExt, path::PathBuf};
use tokio::net::UnixListener;
pub(crate) struct PeerFixture {
    pub(crate) proof: VerifiedUnixPeer,
    lifetime: Lifetime,
    clients: Arc<Clients>,
    _server: UnixStream,
    _client: UnixStream,
    listener: UnixListener,
    published: Published,
    root: PathBuf,
}
pub(crate) struct PeerConnection {
    pub(crate) proof: VerifiedUnixPeer,
    lifetime: Lifetime,
    _server: UnixStream,
    _client: UnixStream,
}

impl PeerConnection {
    pub(crate) fn close_peer(&self) {
        self.lifetime.close();
    }
}

impl PeerFixture {
    pub(crate) async fn new(instance: Uuid) -> Self {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).unwrap();
        let root = std::env::temp_dir().join(format!("soda-auth-peer-{}", Uuid::from_bytes(bytes)));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let clients = Clients::new();
        let (files, _) = StateFiles::open(root.clone(), clients.clone())
            .await
            .unwrap();
        let (listener, published) = endpoint::bind(files, instance).await.unwrap();
        let located = Located::read(root.clone()).await.unwrap();
        let (accepted, connected) = tokio::join!(listener.accept(), located.connect());
        let (server, _) = accepted.unwrap();
        let client = connected.unwrap();
        let checked = published.current_root().await.unwrap();
        let (proof, lifetime) = authenticate(&server, &checked, instance, instance).unwrap();
        Self {
            proof,
            lifetime,
            clients,
            _server: server,
            _client: client,
            listener,
            published,
            root,
        }
    }
    pub(crate) fn sink(&self) -> Arc<dyn RevocationSink> {
        self.clients.clone()
    }
    pub(crate) async fn another_peer(&self) -> PeerConnection {
        let located = Located::read(self.root.clone()).await.unwrap();
        let (accepted, connected) = tokio::join!(self.listener.accept(), located.connect());
        let (server, _) = accepted.unwrap();
        let client = connected.unwrap();
        let checked = self.published.current_root().await.unwrap();
        let instance = self.proof.instance_id();
        let (proof, lifetime) = authenticate(&server, &checked, instance, instance).unwrap();
        PeerConnection {
            proof,
            lifetime,
            _server: server,
            _client: client,
        }
    }
    pub(crate) fn close_peer(&self) {
        self.lifetime.close();
    }
    pub(crate) fn register(&self, auth: &AuthService, secret: Secret) -> Lease {
        Lease(self.clients.register(auth, secret).unwrap())
    }
}
impl Drop for PeerFixture {
    fn drop(&mut self) {
        self.lifetime.close();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
pub(crate) struct Lease(ClientLease);
impl Lease {
    pub(crate) fn authorized(&self, auth: &AuthService) -> bool {
        self.0.authorized(auth)
    }
    pub(crate) async fn cancelled(&mut self) {
        self.0.cancelled().await;
    }
}
