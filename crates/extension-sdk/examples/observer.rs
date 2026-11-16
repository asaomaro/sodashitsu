//! A native extension: log to stderr and keep stdout exclusively for the SDK.
use serde_json::json;
use sodashitsu_extension_sdk::{CallOptions, ErrorKind, Options, Session};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if run().await.is_err() {
        eprintln!("Rust SDK observer failed");
        std::process::exit(1);
    }
}
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut session = Session::stdio(Options::default()).await?;
    let hello = session.hello();
    if let Ok(id) = std::env::var("SODA_EXTENSION_RUN_ID") {
        assert_eq!(id, hello.run_id().to_string());
    }
    if let Ok(id) = std::env::var("SODA_EXTENSION_ID") {
        assert_eq!(id, hello.extension().id());
    }
    assert!(std::env::var_os("SODACTL_TOKEN").is_none());
    assert!(std::env::var_os("SODA_PANE_ID").is_none());
    eprintln!(
        "{}",
        json!({"event":"ready","kind":"rust-sdk","pid":std::process::id(),"run_id":hello.run_id().to_string(),"root":hello.extension().root()})
    );
    let client = session.client();
    let (features, panes, unsupported) = tokio::join!(
        client.call("ext.features", None, CallOptions::default()),
        client.call("ext.panes", None, CallOptions::default()),
        client.call("ext.approve", None, CallOptions::default())
    );
    let features = features?.ok_or("missing features")?;
    assert_eq!(features["methods"], json!(session.hello().methods()));
    let panes = panes?.ok_or("missing panes")?;
    assert!(panes.is_array());
    let error = unsupported.expect_err("host must not expose management to extension");
    assert_eq!(error.kind(), ErrorKind::Business);
    assert_eq!(error.service().unwrap().code(), "unsupported");
    eprintln!("{}", json!({"event":"panes","panes":panes}));
    eprintln!("{}", json!({"event":"verified"}));
    if std::env::args().any(|arg| arg == "--close") {
        assert!(session.close().await?.transport_closed);
        assert_eq!(
            Session::stdio(Options::default()).await.unwrap_err().kind(),
            ErrorKind::AlreadyClaimed
        );
        eprintln!("{}", json!({"event":"closed","singleton":true}));
        return Ok(());
    }
    while let Some(event) = session.next_event().await? {
        if event.kind() == "ext.panes" {
            eprintln!(
                "{}",
                json!({"event":"panes","panes":event.value()["panes"]})
            );
        }
    }
    assert!(session.closed().await.transport_closed);
    Ok(())
}
