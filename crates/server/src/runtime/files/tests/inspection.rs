use super::*;
#[tokio::test]
async fn inspection_bridge_requires_actual_same_runtime_and_same_owner() {
    let f = Fixture::new().await;
    let other = Fixture::new().await;
    let caller = f.caller();
    let binding: InspectionBinding = f.broker.inspection_binding(&caller, f.workspace).unwrap();
    assert_eq!(binding.workspace(), f.workspace.as_uuid());
    assert_eq!(binding.project(), f.project.to_str().unwrap());
    assert_eq!(
        f.broker.with_inspection(&caller, &binding, || Ok(17)),
        Ok(17)
    );
    assert_eq!(
        f.broker
            .with_inspection(&f.another().await, &binding, || Ok(())),
        Err(Failure::NotFound)
    );
    assert_eq!(
        other.broker.with_inspection(&caller, &binding, || Ok(())),
        Err(Failure::Unauthorized)
    );
    assert!(
        other
            .broker
            .inspection_binding(&caller, other.workspace)
            .is_err()
    );
    other.finish().await;
    f.finish().await;
}
#[tokio::test]
async fn inspection_bridge_rejects_project_aba_but_retains_unrelated_publications() {
    let f = Fixture::new().await;
    let caller = f.caller();
    let binding = f.broker.inspection_binding(&caller, f.workspace).unwrap();
    f.edit(|s| s.workspaces[1].project_dir = None);
    assert_eq!(
        f.broker.with_inspection(&caller, &binding, || Ok(())),
        Ok(())
    );
    f.edit(|s| s.workspaces[0].project_dir = None);
    assert!(f.broker.inspection_binding(&caller, f.workspace).is_err());
    assert_eq!(
        f.broker.with_inspection(&caller, &binding, || Ok(())),
        Err(Failure::Stale)
    );
    f.edit(|s| s.workspaces[0].project_dir = Some(f.project.to_str().unwrap().into()));
    assert_eq!(
        f.broker.with_inspection(&caller, &binding, || Ok(())),
        Err(Failure::Stale)
    );
    let fresh = f.broker.inspection_binding(&caller, f.workspace).unwrap();
    assert_eq!(f.broker.with_inspection(&caller, &fresh, || Ok(())), Ok(()));
    f.finish().await;
}
#[tokio::test]
async fn inspection_bridge_revocation_and_stop_never_enter_the_adoption_closure() {
    let f = Fixture::new().await;
    let caller = f.caller();
    let binding = f.broker.inspection_binding(&caller, f.workspace).unwrap();
    auth_command(
        &f.auth,
        Command::Logout {
            session_id: f.secret.clone(),
        },
    )
    .await
    .unwrap();
    let called = AtomicBool::new(false);
    assert!(
        f.broker
            .with_inspection(&caller, &binding, || {
                called.store(true, Ordering::Release);
                Ok(())
            })
            .is_err()
    );
    assert!(!called.load(Ordering::Acquire));
    f.finish().await;
    let f = Fixture::new().await;
    let caller = f.caller();
    let binding = f.broker.inspection_binding(&caller, f.workspace).unwrap();
    f.clients.stop();
    assert!(
        f.broker
            .with_inspection(&caller, &binding, || {
                called.store(true, Ordering::Release);
                Ok(())
            })
            .is_err()
    );
    assert!(!called.load(Ordering::Acquire));
    f.finish().await;
}
