#![cfg(feature = "test-support")]
mod common;
#[tokio::test]
async fn frozen_auth_service_traces_match() {
    let oracle: serde_json::Value =
        serde_json::from_str(include_str!("../../../tools/compat/auth/oracle.json")).unwrap();
    assert_eq!(common::replay(&oracle).await.unwrap(), 106);
}
