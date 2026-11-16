//! Real registry/auth and owner queue, including bindings internal callers must preserve.
use super::*;
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn queued_changes_keep_session_binding_and_a_full_queue_does_not_create_a_record() {
    let path = directory();
    let file = path.join("extensions.json");
    std::fs::write(&file,json!({"schema_version":1,"extensions":[{"id":"blocked","execution":{"kind":"native","program":"/bin/sleep","args":["60"]}}]}).to_string()).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let clients = Clients::new();
    let (files, _) = StateFiles::open(path.clone(), clients.clone())
        .await
        .unwrap();
    let auth =
        AuthService::start(files.clone(), auth::Options::default(), clients.clone()).unwrap();
    auth_command(&auth, auth::Command::Initialize)
        .await
        .unwrap();
    let token = match auth_command(&auth, auth::Command::EnsureToken)
        .await
        .unwrap()
    {
        auth::Reply::TokenIssue {
            token: Some(token), ..
        } => token,
        other => panic!("{other:?}"),
    };
    let a = match auth_command(
        &auth,
        auth::Command::Login {
            token: token.clone(),
        },
    )
    .await
    .unwrap()
    {
        auth::Reply::Login {
            session_id: Some(id),
        } => id,
        other => panic!("{other:?}"),
    };
    let b = match auth_command(&auth, auth::Command::Login { token })
        .await
        .unwrap()
    {
        auth::Reply::Login {
            session_id: Some(id),
        } => id,
        other => panic!("{other:?}"),
    };
    // The same registry factory used by successful websocket admission.
    let lease_a = clients.register(&auth, a.clone()).unwrap();
    let lease_b = clients.register(&auth, b.clone()).unwrap();
    let grant_a = lease_a.grant(&auth).unwrap();
    let grant_b = lease_b.grant(&auth).unwrap();
    let (entered, entry) = oneshot::channel();
    let (release, blocked) = std::sync::mpsc::channel();
    let mut options = Options::new(path.clone(), path.clone(), path.clone());
    options.resolver = Arc::new(BlockedResolver {
        entered: Mutex::new(Some(entered)),
        release: Mutex::new(blocked),
    });
    let receiver = Source::new(Arc::new(SessionDocument::empty(0)));
    let displays = crate::runtime::displays::Broker::new(
        receiver.clone(),
        clients.clone(),
        options.clock.clone(),
    )
    .unwrap();
    let controller = Controller::with_ports(
        options,
        Arc::new(control::ScreenPorts::new(clients.clone(), displays.clone(), None).unwrap()),
    )
    .unwrap();
    let host = Arc::new(
        Host::own(
            controller,
            files.clone(),
            clients.clone(),
            auth.clone(),
            receiver.clone(),
            displays,
            crate::runtime::apps::Broker::new(receiver, clients.clone(), auth.clone()).unwrap(),
        )
        .unwrap(),
    );
    tokio::time::timeout(Duration::from_secs(3), entry)
        .await
        .unwrap()
        .unwrap();
    let digest = host.controller.registration("user:blocked").unwrap().digest;
    let id = sodashitsu_domain::new_id().unwrap();
    let foreign = ChangeRequest {
        operation_id: id,
        key: "user:blocked".into(),
        digest,
        change: Change::Enabled { enabled: false },
        grant: grant_b,
    };
    let request = {
        let host = host.clone();
        let a = a.clone();
        tokio::spawn(async move { host.call(a, Operation::Change(foreign)).await })
    };
    tokio::time::timeout(Duration::from_secs(1), async {
        while host.send.capacity() != 7 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let mut reads = Vec::new();
    for _ in 0..7 {
        let host = host.clone();
        let a = a.clone();
        reads.push(tokio::spawn(async move {
            host.call(a, Operation::Log("user:blocked".into())).await
        }));
    }
    tokio::time::timeout(Duration::from_secs(1), async {
        while host.send.capacity() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let unaccepted = sodashitsu_domain::new_id().unwrap();
    let valid = ChangeRequest {
        operation_id: unaccepted,
        key: "user:blocked".into(),
        digest,
        change: Change::Enabled { enabled: false },
        grant: grant_a,
    };
    assert_eq!(
        host.call(a.clone(), Operation::Change(valid)).await,
        Err(Error::Busy)
    );
    assert_eq!(host.operation(&a, unaccepted), Err(Error::NotFound));
    assert_eq!(host.operation(&a, id).unwrap()["status"], "queued");
    release.send(()).unwrap();
    assert_eq!(request.await.unwrap(), Err(Error::Unauthorized));
    let rejected = host.operation(&a, id).unwrap();
    assert_eq!(rejected["status"], "rejected");
    assert_eq!(rejected["effect"], "none");
    assert_eq!(rejected["error"], "unauthorized");
    assert!(!path.join("extension-state.json").exists());
    for read in reads {
        read.await.unwrap().unwrap();
    }
    drop(lease_a);
    drop(lease_b);
    clients.stop();
    host.wait_stopped().await.unwrap();
    finish_auth(&auth, &files).await.unwrap();
    drop(host);
    drop(auth);
    drop(files);
    std::fs::remove_dir_all(path).unwrap();
}
