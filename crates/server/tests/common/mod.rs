#![allow(dead_code)]
use serde_json::{Value, json};
use sodashitsu_server::auth::*;
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};
pub struct MemoryStore {
    pub data: Mutex<Option<AuthData>>,
    pub writes: AtomicUsize,
}
impl MemoryStore {
    pub fn new(data: Option<AuthData>) -> Self {
        Self {
            data: Mutex::new(data),
            writes: AtomicUsize::new(0),
        }
    }
    pub fn value(&self) -> Value {
        self.data
            .lock()
            .unwrap()
            .as_ref()
            .map(|d| serde_json::from_slice(&d.to_json().unwrap()).unwrap())
            .unwrap_or(Value::Null)
    }
}
impl AuthStorage for MemoryStore {
    fn load(&self) -> StorageFuture<'_, Option<AuthData>> {
        Box::pin(async { Ok(self.data.lock().map_err(|_| Error::Storage)?.clone()) })
    }
    fn save(&self, data: AuthData) -> StorageFuture<'_, ()> {
        Box::pin(async move {
            self.writes.fetch_add(1, Ordering::SeqCst);
            *self.data.lock().map_err(|_| Error::Storage)? = Some(data);
            Ok(())
        })
    }
}
pub struct Events {
    pub ids: Mutex<Vec<String>>,
}
impl Events {
    pub fn new() -> Self {
        Self {
            ids: Mutex::new(vec![]),
        }
    }
    pub fn value(&self) -> Value {
        json!(self.ids.lock().unwrap().clone())
    }
}
impl RevocationSink for Events {
    fn revoked(&self, id: &Secret) {
        self.ids.lock().unwrap().push(id.expose().into());
    }
}
pub async fn call(service: &AuthService, command: Command) -> Result<Reply> {
    let mut op = service.submit(command)?;
    op.wait_until(tokio::time::Instant::now() + std::time::Duration::from_secs(20))
        .await?
        .ok_or(Error::Internal)
}
pub async fn stop(service: &AuthService) -> Result<()> {
    call(service, Command::Shutdown).await?;
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while service.health() != Health::Stopped {
            tokio::task::yield_now().await;
        }
    })
    .await
    .map_err(|_| Error::Internal)?;
    Ok(())
}
