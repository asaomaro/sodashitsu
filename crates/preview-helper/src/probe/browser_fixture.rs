use super::*;
use std::io::{BufRead, Write};

#[tokio::test]
#[ignore = "needs the real Chromium loopback proof smoke runner"]
async fn chromium_loopback_proof_fixture() {
    let binding = Binding::new(
        Uuid::from_u128(1),
        Route::Local,
        Uuid::from_u128(2),
        std::env::var("SODA_PROBE_PARENT").expect("fixture parent"),
    )
    .expect("valid fixture binding");
    let mut probe = Probe::listen(binding.clone(), Instant::now() + LIFETIME)
        .await
        .expect("fixture listener");
    println!(
        "PROBE_LOCATOR {}",
        serde_json::to_string(probe.locator()).unwrap()
    );
    io::stdout().flush().unwrap();
    let entered = tokio::task::spawn_blocking(|| {
        let mut line = String::new();
        io::stdin()
            .lock()
            .read_line(&mut line)
            .expect("proof input");
        serde_json::from_str(&line)
            .ok()
            .and_then(|value| Proof::parse(value).ok())
    })
    .await
    .expect("fixture input worker");
    let accepted = entered
        .as_ref()
        .is_some_and(|proof| probe.consume(&binding, proof));
    let replay = entered
        .as_ref()
        .is_some_and(|proof| probe.consume(&binding, proof));
    probe.close().await;
    println!(
        "PROBE_RESULT {}",
        serde_json::json!({ "accepted": accepted, "replay": replay })
    );
    io::stdout().flush().unwrap();
    assert!(
        accepted && !replay,
        "proof consumption or replay check failed"
    );
}
