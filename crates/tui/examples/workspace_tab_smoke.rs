//! Run the standard workspace viewer through a test management relay.

#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use sodashitsu_tui::{connection::Endpoint, view::run_workspace_tab};

    let mut args = std::env::args().skip(1);
    let endpoint = Endpoint::parse(&args.next().ok_or("missing fixture URL")?)?;
    let tab = args.next().ok_or("missing fixture tab")?.parse()?;
    let session = std::env::var("SODA_SESSION")?;
    run_workspace_tab(&endpoint, tab, &session).await?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn main() {}
