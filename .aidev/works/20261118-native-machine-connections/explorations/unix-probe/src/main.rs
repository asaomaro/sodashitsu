use std::{os::linux::net::SocketAddrExt, os::unix::fs::MetadataExt};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::{UnixListener, UnixStream}};
#[tokio::main]
async fn main() -> std::io::Result<()> {
    let uid = std::fs::metadata(std::env::var_os("HOME").unwrap())?.uid();
    let addr: tokio::net::unix::SocketAddr = std::os::unix::net::SocketAddr::from_abstract_name(format!("soda-research-{}", std::process::id()))?.into();
    let listener = UnixListener::bind_addr(&addr)?;
    let owner = tokio::spawn(async move {
        let (mut peer, _) = listener.accept().await?;
        assert_eq!(peer.peer_cred()?.uid(), uid);
        peer.write_all(b"peer-cred-ok").await?;
        Ok::<_, std::io::Error>(())
    });
    let mut client = tokio::time::timeout(std::time::Duration::from_secs(5), UnixStream::connect_addr(&addr)).await??;
    assert_eq!(client.peer_cred()?.uid(), uid);
    let mut value = [0; 12];
    client.read_exact(&mut value).await?;
    assert_eq!(&value, b"peer-cred-ok");
    owner.await??;
    println!("Tokio1.54.1 safe abstract Unix bind/connect + both peer UID checks + joined IO: pass");
    Ok(())
}
