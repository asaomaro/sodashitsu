#![allow(dead_code)]
use serde_json::{Value, json};
use sodashitsu_server::auth::*;
use std::sync::{
    Arc, Mutex,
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
fn result(reply: Reply) -> Value {
    match reply {
        Reply::Unit => Value::Null,
        Reply::TokenIssue { created, token } => match token {
            Some(token) => json!({"created":created,"token":token.expose()}),
            None => json!({"created":created}),
        },
        Reply::Login { session_id } => match session_id {
            Some(id) => json!({"ok":true,"sessionId":id.expose()}),
            None => json!({"ok":false}),
        },
        Reply::Session { session_id } => json!(session_id.expose()),
        Reply::ResetToken { token } => json!(token.expose()),
    }
}
pub async fn replay(oracle: &Value) -> Result<usize> {
    let epoch = canonical_millis("2026-11-15T00:00:00.000Z")?;
    let mut steps = 0;
    for c in oracle["cases"].as_array().ok_or(Error::InvalidData)? {
        let store = Arc::new(MemoryStore::new(Some(AuthData::parse(
            &serde_json::to_vec(&c["initial"]).unwrap(),
        )?)));
        let env = Arc::new(TestEnvironment::new(epoch));
        let mut now = epoch;
        let mut events = Arc::new(Events::new());
        let pool = CryptoPool::new();
        let options = Options {
            cookie_name: CookieName::for_session(c["sessionName"].as_str())?,
        };
        let mut service = AuthService::start_for_test(
            store.clone(),
            options.clone(),
            pool.clone(),
            events.clone(),
            env.clone(),
        )?;
        let mut token = String::new();
        let mut ids: Vec<String> = vec![];
        for (op, expected) in c["ops"]
            .as_array()
            .unwrap()
            .iter()
            .zip(c["results"].as_array().unwrap())
        {
            let actual = match op["type"].as_str().unwrap() {
                "initialize" => result(call(&service, Command::Initialize).await?),
                "ensure" => {
                    let r = result(call(&service, Command::EnsureToken).await?);
                    if let Some(t) = r["token"].as_str() {
                        token = t.into();
                    }
                    r
                }
                "login" => {
                    let r = result(
                        call(
                            &service,
                            Command::Login {
                                token: Secret::new(if op["correct"] == true {
                                    token.clone()
                                } else {
                                    op["value"].as_str().unwrap_or("wrong-dummy-token").into()
                                }),
                            },
                        )
                        .await?,
                    );
                    if let Some(id) = r["sessionId"].as_str() {
                        ids.push(id.into());
                    }
                    r
                }
                "issue" => {
                    let r = result(
                        call(
                            &service,
                            Command::IssueSession {
                                expected_version: op["version"]
                                    .as_str()
                                    .map(|s| Secret::new(s.into())),
                            },
                        )
                        .await?,
                    );
                    ids.push(r.as_str().unwrap().into());
                    r
                }
                "verify" => {
                    let id = if op["unknown"] == true {
                        Some("unknown-dummy-session")
                    } else {
                        op["value"].as_str().or_else(|| {
                            ids.get(op["index"].as_u64().unwrap_or(0) as usize)
                                .map(String::as_str)
                        })
                    };
                    json!(service.verify_session(id))
                }
                "advance" => {
                    now += op["ms"].as_i64().unwrap();
                    env.set_now(now);
                    json!(now)
                }
                "flush" => result(call(&service, Command::PersistTouched).await?),
                "logout" => {
                    let id = if op["unknown"] == true {
                        "unknown-dummy-session"
                    } else {
                        &ids[op["index"].as_u64().unwrap_or(0) as usize]
                    };
                    result(
                        call(
                            &service,
                            Command::Logout {
                                session_id: Secret::new(id.into()),
                            },
                        )
                        .await?,
                    )
                }
                "reset" => {
                    let r = result(call(&service, Command::ResetToken).await?);
                    token = r.as_str().unwrap().into();
                    r
                }
                "cookie" => {
                    let mut r = json!({"set":service.cookies().build_set(&Secret::new(op["value"].as_str().unwrap().into()),op["secure"]==true)?,"clear":service.cookies().build_clear(op["secure"]==true)?});
                    if let Some(parsed) = service.cookies().parse(op["header"].as_str()) {
                        r["parsed"] = json!(parsed.expose());
                    }
                    r
                }
                "restart" => {
                    // Source has no transport teardown method. Keep observations before
                    // Rust-only Shutdown, then give the new instance its own sink.
                    let prior = events.ids.lock().unwrap().clone();
                    stop(&service).await?;
                    events = Arc::new(Events {
                        ids: Mutex::new(prior),
                    });
                    service = AuthService::start_for_test(
                        store.clone(),
                        options.clone(),
                        pool.clone(),
                        events.clone(),
                        env.clone(),
                    )?;
                    result(call(&service, Command::Initialize).await?)
                }
                _ => return Err(Error::InvalidData),
            };
            let memory: Value = serde_json::from_slice(&service.snapshot()?.to_json()?).unwrap();
            let snapshot = json!({"result":actual,"data":store.value(),"memory":memory,"writeCount":store.writes.load(Ordering::SeqCst),"revoked":events.value(),"version":service.credential_version().expose()});
            assert_eq!(
                snapshot, *expected,
                "{} step {} ({})",
                c["name"], steps, op["type"]
            );
            steps += 1;
        }
        stop(&service).await?;
    }
    Ok(steps)
}
