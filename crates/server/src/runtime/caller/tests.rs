use super::*;
use crate::{
    auth::{Command, Options, Reply},
    runtime::{auth_command, finish_auth, storage::StateFiles},
};
use std::path::PathBuf;
struct Fixture {
    auth: AuthService,
    files: Arc<StateFiles>,
    clients: Arc<Clients>,
    path: PathBuf,
    token: Secret,
}
impl Fixture {
    async fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-caller-current-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        let clients = Clients::new();
        let (files, _) = StateFiles::open(path.clone(), clients.clone())
            .await
            .unwrap();
        let auth = AuthService::start(files.clone(), Options::default(), clients.clone()).unwrap();
        auth_command(&auth, Command::Initialize).await.unwrap();
        let Reply::TokenIssue {
            token: Some(token), ..
        } = auth_command(&auth, Command::EnsureToken).await.unwrap()
        else {
            panic!("initial token")
        };
        Self {
            auth,
            files,
            clients,
            path,
            token,
        }
    }
    async fn login(&self) -> Secret {
        let Reply::Login {
            session_id: Some(session),
        } = auth_command(
            &self.auth,
            Command::Login {
                token: self.token.clone(),
            },
        )
        .await
        .unwrap()
        else {
            panic!("actual login")
        };
        session
    }
    fn grant(&self, session: Secret) -> CallerGrant {
        CallerGrant::new(self.auth.clone(), self.clients.clone(), session).unwrap()
    }
    async fn finish(self) {
        finish_auth(&self.auth, &self.files).await.unwrap();
        let path = self.path.clone();
        drop(self);
        std::fs::remove_dir_all(path).unwrap();
    }
}
#[tokio::test]
async fn actual_login_creates_session_caller_and_bootstrap_token_is_not_a_session() {
    let f = Fixture::new().await;
    assert!(matches!(
        CallerGrant::new(f.auth.clone(), f.clients.clone(), f.token.clone()),
        Err(Error::Unauthorized)
    ));
    let a = f.login().await;
    let b = f.login().await;
    let ga = f.grant(a.clone());
    let gb = f.grant(b);
    ga.check().unwrap();
    assert_eq!(ga.owner(), crate::auth::verifier(&a));
    assert_ne!(ga.owner(), gb.owner());
    assert_eq!(format!("{ga:?}"), "CallerGrant([redacted])");
    drop(ga);
    drop(gb);
    f.finish().await;
}
#[tokio::test]
async fn actual_logout_and_rotation_revoke_existing_caller_clones() {
    let f = Fixture::new().await;
    let session = f.login().await;
    let grant = f.grant(session.clone());
    let copy = grant.clone();
    auth_command(
        &f.auth,
        Command::Logout {
            session_id: session,
        },
    )
    .await
    .unwrap();
    assert_eq!(grant.check(), Err(Error::Unauthorized));
    assert_eq!(copy.check(), Err(Error::Unauthorized));
    let next = f.grant(f.login().await);
    auth_command(&f.auth, Command::ResetToken).await.unwrap();
    assert_eq!(next.check(), Err(Error::Unauthorized));
    drop(next);
    drop(copy);
    drop(grant);
    f.finish().await;
}
#[tokio::test]
async fn stopped_clients_reject_a_previously_valid_actual_session() {
    let f = Fixture::new().await;
    let grant = f.grant(f.login().await);
    grant.check().unwrap();
    f.clients.stop();
    assert_eq!(grant.check(), Err(Error::Unauthorized));
    drop(grant);
    f.finish().await;
}
