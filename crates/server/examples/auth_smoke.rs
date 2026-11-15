//! Production auth feature smoke. Own in-memory state only; no files or listeners.
use sodashitsu_server::auth::*;
use std::sync::{Arc, Mutex};
#[derive(Default)]
struct Store(Mutex<Option<AuthData>>);
impl AuthStorage for Store {
    fn load(&self) -> StorageFuture<'_, Option<AuthData>> {
        Box::pin(async { Ok(self.0.lock().map_err(|_| Error::Storage)?.clone()) })
    }
    fn save(&self, data: AuthData) -> StorageFuture<'_, ()> {
        Box::pin(async move {
            *self.0.lock().map_err(|_| Error::Storage)? = Some(data);
            Ok(())
        })
    }
}
#[derive(Default)]
struct Sink(Mutex<Vec<Secret>>);
impl RevocationSink for Sink {
    fn revoked(&self, id: &Secret) {
        self.0.lock().unwrap().push(id.clone());
    }
}
async fn call(s: &AuthService, c: Command) -> Result<Reply> {
    s.submit(c)?
        .wait_until(tokio::time::Instant::now() + std::time::Duration::from_secs(5))
        .await?
        .ok_or(Error::Internal)
}
async fn stop(s: &AuthService) -> Result<()> {
    call(s, Command::Shutdown).await?;
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while s.health() != Health::Stopped {
            tokio::task::yield_now().await;
        }
    })
    .await
    .map_err(|_| Error::Internal)
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let store = Arc::new(Store::default());
    let sink = Arc::new(Sink::default());
    let s = AuthService::start(store.clone(), Options::default(), sink.clone())?;
    let Reply::TokenIssue {
        created: true,
        token: Some(token),
    } = call(&s, Command::EnsureToken).await?
    else {
        return Err(Error::Internal);
    };
    let version = s.credential_version().ok_or(Error::Internal)?;
    assert!(matches!(
        call(
            &s,
            Command::Login {
                token: random_secret()?
            }
        )
        .await?,
        Reply::Login { session_id: None }
    ));
    let Reply::Login {
        session_id: Some(id),
    } = call(
        &s,
        Command::Login {
            token: token.clone(),
        },
    )
    .await?
    else {
        return Err(Error::Internal);
    };
    assert!(s.verify_session(Some(&id)));
    let cookie = format!("{}={}", s.cookies().as_str(), id.expose());
    assert_eq!(s.cookies().parse(Some(&cookie)), Some(id.clone()));
    let bytes = store.0.lock().unwrap().as_ref().unwrap().to_json()?;
    let text = std::str::from_utf8(&bytes).map_err(|_| Error::Internal)?;
    assert!(!text.contains(token.expose()) && !text.contains(id.expose()));
    let restored = AuthData::parse(&bytes)?;
    stop(&s).await?;
    assert!(sink.0.lock().unwrap().contains(&id));
    let store = Arc::new(Store(Mutex::new(Some(restored))));
    let sink = Arc::new(Sink::default());
    let s = AuthService::start(store.clone(), Options::default(), sink.clone())?;
    call(&s, Command::Initialize).await?;
    assert_eq!(s.credential_version(), Some(version));
    assert!(s.verify_session(Some(&id)));
    let Reply::ResetToken { token: new_token } = call(&s, Command::ResetToken).await? else {
        return Err(Error::Internal);
    };
    assert_ne!(s.credential_version(), Some(version));
    assert!(!s.verify_session(Some(&id)));
    assert!(sink.0.lock().unwrap().contains(&id));
    assert!(matches!(
        call(&s, Command::Login { token }).await?,
        Reply::Login { session_id: None }
    ));
    let Reply::Login {
        session_id: Some(new_id),
    } = call(&s, Command::Login { token: new_token }).await?
    else {
        return Err(Error::Internal);
    };
    call(
        &s,
        Command::Logout {
            session_id: new_id.clone(),
        },
    )
    .await?;
    assert!(!s.verify_session(Some(&new_id)));
    assert!(sink.0.lock().unwrap().contains(&new_id));
    assert_eq!(store.0.lock().unwrap().as_ref().unwrap().session_count(), 0);
    stop(&s).await?;
    println!(
        "native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)"
    );
    Ok(())
}
