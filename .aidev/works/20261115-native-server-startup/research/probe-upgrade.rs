use std::{time::Duration,sync::{Arc,atomic::{AtomicBool,Ordering}},pin::Pin,task::{Context,Poll},io};
use hyper_util::{rt::{TokioIo,TokioTimer},service::TowerToHyperService};
use tokio::io::{AsyncRead,AsyncWrite,ReadBuf};
use axum::extract::ws::{WebSocketUpgrade,Message};
struct Held{io:tokio::net::TcpStream,dropped:Arc<AtomicBool>}
impl Drop for Held{fn drop(&mut self){self.dropped.store(true,Ordering::SeqCst);}}
impl AsyncRead for Held{fn poll_read(mut self:Pin<&mut Self>,cx:&mut Context<'_>,buf:&mut ReadBuf<'_>)->Poll<io::Result<()>>{Pin::new(&mut self.io).poll_read(cx,buf)}}
impl AsyncWrite for Held{fn poll_write(mut self:Pin<&mut Self>,cx:&mut Context<'_>,buf:&[u8])->Poll<io::Result<usize>>{Pin::new(&mut self.io).poll_write(cx,buf)} fn poll_flush(mut self:Pin<&mut Self>,cx:&mut Context<'_>)->Poll<io::Result<()>>{Pin::new(&mut self.io).poll_flush(cx)} fn poll_shutdown(mut self:Pin<&mut Self>,cx:&mut Context<'_>)->Poll<io::Result<()>>{Pin::new(&mut self.io).poll_shutdown(cx)}}
#[tokio::main]
async fn main()->Result<(),Box<dyn std::error::Error>>{
 let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await?;let address=listener.local_addr()?;let dropped=Arc::new(AtomicBool::new(false));let seen=dropped.clone();
 let task=tokio::spawn(async move{let(socket,_)=listener.accept().await.unwrap();let app=axum::Router::new().route("/ws",axum::routing::get(|ws:WebSocketUpgrade|async{ws.protocols(["soda.v1"]).read_buffer_size(4096).write_buffer_size(0).max_message_size(1024).max_frame_size(1024).max_write_buffer_size(5*1024*1024).on_upgrade(|mut socket|async move{socket.send(Message::Text("ready".into())).await.unwrap();let _=socket.recv().await;})}));hyper::server::conn::http1::Builder::new().timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(2)).max_header_size(16384).max_headers(64).max_buf_size(32768).keep_alive(true).serve_connection(TokioIo::new(Held{io:socket,dropped:seen}),TowerToHyperService::new(app)).with_upgrades().await.unwrap();});
 use tokio_tungstenite::tungstenite::client::IntoClientRequest;
 let mut request=format!("ws://{address}/ws").into_client_request()?;request.headers_mut().insert("Sec-WebSocket-Protocol","soda.v1".parse()?);
 let(mut socket,response)=tokio_tungstenite::connect_async(request).await?;assert_eq!(response.headers()["Sec-WebSocket-Protocol"],"soda.v1");task.await?;assert!(!dropped.load(Ordering::SeqCst));socket.close(None).await?;for _ in 0..100{if dropped.load(Ordering::SeqCst){println!("bounded HTTP1 upgrade retains IO ownership through WS lifetime: pass");return Ok(());}tokio::time::sleep(Duration::from_millis(10)).await;}panic!("IO not released")
}
