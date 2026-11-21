use super::*;
use futures_util::SinkExt;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{Message, protocol::Role},
};

pub(crate) async fn pair<Fut: Future<Output = ()> + Send + 'static>(
    welcome: Value,
    body: impl FnOnce(WebSocketStream<TcpStream>) -> Fut + Send + 'static,
) -> (
    Result<Socket<TcpStream>, CallError>,
    tokio::task::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut ws = WebSocketStream::from_raw_socket(tcp, Role::Server, None).await;
        ws.send(Message::Text(welcome.to_string().into()))
            .await
            .unwrap();
        body(ws).await;
    });
    let tcp = TcpStream::connect(address).await.unwrap();
    (
        Socket::from_upgraded(tcp, Instant::now() + Duration::from_secs(3)).await,
        server,
    )
}

pub(crate) fn welcome() -> Value {
    json!({"event":"welcome","connection_id":"11111111-1111-4111-8111-111111111111"})
}
