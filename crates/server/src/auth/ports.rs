use super::{AuthData, Result, Secret};
use std::{future::Future, pin::Pin};
pub type StorageFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;
/// Trusted backend. None means missing; invalid/unavailable data must be Err.
/// Accepted saves must report a settled outcome. No overlapping saves are issued.
pub trait AuthStorage: Send + Sync + 'static {
    fn load(&self) -> StorageFuture<'_, Option<AuthData>>;
    fn save(&self, data: AuthData) -> StorageFuture<'_, ()>;
}
/// Trusted transport binding. Apply invalidation synchronously without blocking.
pub trait RevocationSink: Send + Sync + 'static {
    fn revoked(&self, id: &Secret);
}
/// Explicit sink for standalone use with no connected clients.
pub struct NoopRevocations;
impl RevocationSink for NoopRevocations {
    fn revoked(&self, _: &Secret) {}
}
