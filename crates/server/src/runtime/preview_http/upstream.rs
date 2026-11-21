//! Drive one direct HTTP/1 exchange, checking its lifetime at each socket poll.
use super::{Download, Exchange, IDLE, Upload, accounted};
use crate::runtime::panes::PreviewTransferSource;
use axum::{
    body::Body,
    http::{HeaderMap, HeaderName, HeaderValue, Request, header},
};
use futures_util::{StreamExt, stream};
use hyper_util::rt::TokioIo;
use serde_json::{Map, Value};
use sodashitsu_protocol::web_preview::{Failure, http as protocol};
use std::{
    future::{Future, poll_fn},
    io,
    net::{Ipv4Addr, SocketAddr},
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
    sync::mpsc,
    time::{Instant, sleep_until},
};
use url::Url;

pub(super) async fn run(
    source: PreviewTransferSource,
    exchange: Arc<Exchange>,
    upload: mpsc::Receiver<Upload>,
    download: mpsc::Sender<Download>,
) -> Result<(), Failure> {
    let port = source.port.get();
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let headers = request_headers(&source.request.headers, &source.origin, port)?;
    let body = stream::unfold((upload, false), |(mut upload, ended)| async move {
        if ended {
            return None;
        }
        let item = upload.recv().await?;
        Some((Ok::<_, io::Error>(item.data), (upload, item.end)))
    });
    let mut request = Request::builder()
        .method(source.request.method.as_str())
        .uri(source.request.path.as_str())
        .body(Body::from_stream(body))
        .map_err(|_| Failure::Invalid)?;
    *request.headers_mut() = headers;

    let connect = TcpStream::connect(address);
    tokio::pin!(connect);
    let socket = poll_fn(|cx| match exchange.guard(|| connect.as_mut().poll(cx)) {
        Ok(poll) => poll,
        Err(_) => retired(),
    })
    .await
    .map_err(|_| Failure::Unavailable)?;
    let mut builder = hyper::client::conn::http1::Builder::new();
    builder
        .max_headers(protocol::HEADER_COUNT)
        .max_buf_size(protocol::HEADER_BYTES);
    let activity = Arc::new(Activity::new());
    let (mut sender, connection) = builder
        .handshake(TokioIo::new(OwnedIo {
            socket,
            exchange,
            activity: activity.clone(),
        }))
        .await
        .map_err(|_| Failure::Unavailable)?;
    let consume = async move {
        let response = sender
            .send_request(request)
            .await
            .map_err(|_| Failure::Unavailable)?;
        let (head, body) = response.into_parts();
        let headers = response_headers(head.headers, &source.origin, port)?;
        download
            .send(Download::Head {
                status: head.status.as_u16(),
                headers,
            })
            .await
            .map_err(|_| Failure::Unavailable)?;
        let mut chunks = Body::new(body).into_data_stream();
        let mut bytes = 0;
        while let Some(chunk) = chunks.next().await {
            let mut chunk = chunk.map_err(|_| Failure::Unavailable)?;
            bytes =
                accounted(bytes, chunk.len(), protocol::DOWNLOAD_BYTES).ok_or(Failure::Capacity)?;
            while !chunk.is_empty() {
                let next = chunk.split_to(chunk.len().min(protocol::READ_BYTES));
                download
                    .send(Download::Data(next))
                    .await
                    .map_err(|_| Failure::Unavailable)?;
            }
        }
        Ok(())
    };
    tokio::pin!(consume, connection);
    tokio::select! { biased;
        result = &mut consume => result,
        _ = activity.idle() => Err(Failure::Unavailable),
        _ = &mut connection => consume.await,
    }
}

fn request_headers(
    values: &protocol::Headers,
    origin: &str,
    port: u16,
) -> Result<HeaderMap, Failure> {
    let mut headers = HeaderMap::new();
    let connection_tokens = named_hops(
        values
            .entries()
            .filter(|(name, _)| *name == "connection")
            .flat_map(|(_, values)| values.values())
            .map(String::as_str),
    )
    .map_err(|_| Failure::Invalid)?;
    for (name, values) in values.entries() {
        if hop(name)
            || connection_tokens
                .iter()
                .any(|listed| listed.as_str() == name)
            || matches!(name, "host" | "forwarded")
            || name.starts_with("x-forwarded-")
            || name.starts_with("sec-websocket-")
        {
            continue;
        }
        let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| Failure::Invalid)?;
        for value in values.values() {
            headers.append(
                name.clone(),
                HeaderValue::from_bytes(value.as_bytes()).map_err(|_| Failure::Invalid)?,
            );
        }
    }
    headers.insert(
        header::HOST,
        HeaderValue::from_str(&format!("127.0.0.1:{port}")).map_err(|_| Failure::Invalid)?,
    );
    let host = origin.strip_prefix("http://").ok_or(Failure::Invalid)?;
    headers.insert(
        "x-forwarded-host",
        HeaderValue::from_str(host).map_err(|_| Failure::Invalid)?,
    );
    headers.insert("x-forwarded-proto", HeaderValue::from_static("http"));
    Ok(headers)
}

fn response_headers(
    headers: HeaderMap,
    origin: &str,
    port: u16,
) -> Result<protocol::Headers, Failure> {
    let connection_values = headers
        .get_all(header::CONNECTION)
        .iter()
        .map(|value| value.to_str().map_err(|_| Failure::Unavailable))
        .collect::<Result<Vec<_>, _>>()?;
    let connection_tokens =
        named_hops(connection_values.into_iter()).map_err(|_| Failure::Unavailable)?;
    let mut fields = Map::new();
    for name in headers.keys() {
        if hop(name.as_str())
            || connection_tokens
                .iter()
                .any(|listed| listed == name.as_str())
        {
            continue;
        }
        let values: Vec<_> = headers
            .get_all(name)
            .iter()
            .map(|value| {
                std::str::from_utf8(value.as_bytes())
                    .map(str::to_owned)
                    .map_err(|_| Failure::Unavailable)
            })
            .collect::<Result<_, _>>()?;
        let value = match values.as_slice() {
            [value] if *name == header::LOCATION => Value::String(location(value, origin, port)),
            [value] => Value::String(value.clone()),
            _ => Value::Array(values.into_iter().map(Value::String).collect()),
        };
        fields.insert(name.as_str().to_owned(), value);
    }
    protocol::Headers::parse(Value::Object(fields)).map_err(|_| Failure::Capacity)
}

fn location(value: &str, origin: &str, port: u16) -> String {
    let rewritten = Url::parse(value).ok().filter(|url| {
        url.scheme() == "http"
            && matches!(url.host_str(), Some("127.0.0.1" | "localhost"))
            && url.port_or_known_default() == Some(port)
    });
    rewritten.map_or_else(
        || value.to_owned(),
        |url| format!("{origin}{}", &url[url::Position::BeforePath..]),
    )
}

fn named_hops<'a>(
    values: impl Iterator<Item = &'a str>,
) -> Result<Vec<HeaderName>, axum::http::header::InvalidHeaderName> {
    values
        .flat_map(|value| value.split(','))
        .map(|token| token.trim_matches([' ', '\t']))
        .filter(|token| !token.is_empty())
        .map(|token| HeaderName::from_bytes(token.as_bytes()))
        .collect()
}

fn hop(name: &str) -> bool {
    matches!(
        name,
        "connection"
            | "keep-alive"
            | "proxy-connection"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
    )
}

// This deadline advances on TCP progress. Controller polling has its own clock.
struct Activity(Mutex<Instant>);

impl Activity {
    fn new() -> Self {
        Self(Mutex::new(Instant::now() + IDLE))
    }

    fn progress(&self) {
        *self.0.lock().unwrap() = Instant::now() + IDLE;
    }

    async fn idle(&self) {
        loop {
            let expires = *self.0.lock().unwrap();
            if Instant::now() >= expires {
                return;
            }
            sleep_until(expires).await;
        }
    }
}

struct OwnedIo {
    socket: TcpStream,
    exchange: Arc<Exchange>,
    activity: Arc<Activity>,
}

fn retired<T>() -> Poll<io::Result<T>> {
    Poll::Ready(Err(io::Error::from(io::ErrorKind::PermissionDenied)))
}

impl AsyncRead for OwnedIo {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let Self {
            socket,
            exchange,
            activity,
        } = &mut *self;
        let before = data.filled().len();
        let result = exchange
            .guard(|| Pin::new(socket).poll_read(cx, data))
            .unwrap_or_else(|_| retired());
        if data.filled().len() > before {
            activity.progress();
        }
        result
    }
}

impl AsyncWrite for OwnedIo {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        let Self {
            socket,
            exchange,
            activity,
        } = &mut *self;
        let result = exchange
            .guard(|| Pin::new(socket).poll_write(cx, data))
            .unwrap_or_else(|_| retired());
        if matches!(result, Poll::Ready(Ok(count)) if count > 0) {
            activity.progress();
        }
        result
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let Self {
            socket, exchange, ..
        } = &mut *self;
        exchange
            .guard(|| Pin::new(socket).poll_flush(cx))
            .unwrap_or_else(|_| retired())
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn preview_http_tcp_idle_deadline_restarts_only_after_io_progress() {
        use std::time::Duration;
        let activity = Activity::new();
        let mut idle = std::pin::pin!(activity.idle());
        let tick = Duration::from_millis(1);
        assert!(futures_util::poll!(&mut idle).is_pending());
        tokio::time::advance(IDLE - tick).await;
        assert!(futures_util::poll!(&mut idle).is_pending());
        activity.progress();
        tokio::time::advance(IDLE - tick).await;
        assert!(futures_util::poll!(&mut idle).is_pending());
        tokio::time::advance(tick).await;
        assert!(futures_util::poll!(&mut idle).is_ready());
    }

    #[test]
    fn preview_http_rejects_invalid_hop_nominations_and_keeps_only_end_to_end_headers() {
        let origin = "http://p0123456789abcdef0123456789abcdef.localhost:54000";
        let mut response = HeaderMap::new();
        response.insert(
            header::CONNECTION,
            HeaderValue::from_bytes(b"x-hop, \xff").unwrap(),
        );
        response.insert("x-hop", HeaderValue::from_static("internal only"));
        response.insert("x-end-to-end", HeaderValue::from_static("client visible"));
        assert!(matches!(
            response_headers(response.clone(), origin, 5173),
            Err(Failure::Unavailable)
        ));
        response.insert(header::CONNECTION, HeaderValue::from_static("X-Hop"));
        let saved = response_headers(response, origin, 5173).unwrap();
        let names: Vec<_> = saved.entries().map(|(name, _)| name).collect();
        assert_eq!(names, ["x-end-to-end"]);
    }

    #[test]
    fn preview_http_locations_rewrite_only_the_registered_upstream_origin() {
        let origin = "http://p0123456789abcdef0123456789abcdef.localhost:54000";
        for (from, desired) in [
            (
                "http://127.0.0.1:5173/next?q=1#part",
                Some("/next?q=1#part"),
            ),
            ("http://localhost:5173/", Some("/")),
            ("http://localhost:5174/skip", None),
            ("https://localhost:5173/skip", None),
            ("http://example.test:5173/skip", None),
            ("/next?fixture=1", None),
        ] {
            assert_eq!(
                location(from, origin, 5173),
                desired.map_or_else(|| from.to_owned(), |path| format!("{origin}{path}")),
            );
        }
    }
}
