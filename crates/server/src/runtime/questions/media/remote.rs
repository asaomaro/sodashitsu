use super::{
    Error, Media, Result, SocketSlot, Workers,
    budget::{FILE_BYTES, QuestionBudget, Reservation},
    format::{Format, image_or_audio},
    local,
};
use axum::{
    body::Body,
    http::{Request, Response, StatusCode, header},
};
use futures_util::StreamExt;
use hyper::{body::Incoming, client::conn::http1};
use hyper_util::rt::TokioIo;
use rustls::{ClientConfig, RootCertStore, pki_types::ServerName};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
    sync::{OnceCell, Semaphore},
    time::{Instant, timeout_at},
};
use tokio_rustls::TlsConnector;
use url::Url;

const TIME_LIMIT: Duration = Duration::from_secs(10);
const MAX_REDIRECTS: usize = 3;
const RESPONSE_BUFFER_BYTES: usize = 64 * 1024;
const ACCEPTED_IMAGES: &str = "image/png,image/jpeg,image/gif,image/webp,image/avif,image/svg+xml";

pub(super) struct Fetcher {
    active: Arc<Semaphore>,
    tls: OnceCell<Arc<ClientConfig>>,
}

impl Default for Fetcher {
    fn default() -> Self {
        Self {
            active: Arc::new(Semaphore::new(4)),
            tls: OnceCell::new(),
        }
    }
}

impl Fetcher {
    pub(super) async fn image(
        &self,
        source: &str,
        question: Instant,
        budget: QuestionBudget,
        workers: &Workers,
        slot: Arc<SocketSlot>,
    ) -> Result<Option<Media>> {
        let deadline = question.min(Instant::now() + TIME_LIMIT);
        let result = timeout_at(deadline, async {
            let active = Arc::new(
                self.active
                    .clone()
                    .acquire_owned()
                    .await
                    .map_err(|_| Error::Closed)?,
            );
            follow(
                source,
                &budget,
                |host| {
                    let active = active.clone();
                    let slot = slot.clone();
                    workers.blocking(deadline, slot, move |context| {
                        let _hold = active;
                        context.ensure_live().map_err(|_| Error::Closed)?;
                        let addresses = (host.as_str(), 443)
                            .to_socket_addrs()
                            .map_err(|_| Error::Unavailable)?
                            .collect();
                        context.ensure_live().map_err(|_| Error::Closed)?;
                        Ok(addresses)
                    })
                },
                |host, addresses| {
                    let active = active.clone();
                    let slot = slot.clone();
                    async move {
                        let tls = self
                            .tls
                            .get_or_try_init(|| {
                                workers.blocking(deadline, slot, move |context| {
                                    let _hold = active;
                                    context.ensure_live().map_err(|_| Error::Closed)?;
                                    let certificates = rustls_native_certs::load_native_certs();
                                    let mut roots = RootCertStore::empty();
                                    roots.add_parsable_certificates(certificates.certs);
                                    context.ensure_live().map_err(|_| Error::Closed)?;
                                    client_config(roots)
                                })
                            })
                            .await?;
                        connect(&TlsConnector::from(tls.clone()), &host, &addresses).await
                    }
                },
            )
            .await
        })
        .await;
        match result {
            Ok(Ok(media)) => Ok(Some(media)),
            Ok(Err(Error::Unavailable)) => Ok(None),
            Ok(Err(Error::Closed)) | Err(_) if Instant::now() < question => Ok(None),
            Err(_) => Err(Error::Closed),
            Ok(Err(error)) => Err(error),
        }
    }
}

async fn follow<L, D>(
    source: &str,
    budget: &QuestionBudget,
    mut lookup: impl FnMut(String) -> L,
    mut dial: impl FnMut(String, Vec<SocketAddr>) -> D,
) -> Result<Media>
where
    L: Future<Output = Result<Vec<SocketAddr>>>,
    D: Future<Output = Result<tokio_rustls::client::TlsStream<TcpStream>>>,
{
    let mut url = checked_url(source, None)?;
    for redirects in 0..=MAX_REDIRECTS {
        let mut reservation = budget.reserve();
        let mut body = Vec::new();
        let host = url
            .host_str()
            .ok_or(Error::Unavailable)?
            .trim_matches(['[', ']']);
        let addresses = selected_addresses(host, &mut lookup).await?;
        let stream = dial(host.to_owned(), addresses).await?;
        match exchange(stream, &url, &mut body, &mut reservation).await? {
            Hop::Redirect(next) if redirects < MAX_REDIRECTS => url = next,
            Hop::Redirect(_) => return Err(Error::Unavailable),
            Hop::Image(format) => {
                return Ok(Media {
                    body,
                    format,
                    _reservation: reservation,
                });
            }
        }
    }
    Err(Error::Unavailable)
}

fn checked_url(text: &str, previous: Option<&Url>) -> Result<Url> {
    let text = text.trim();
    if text.is_empty()
        || text.len() > 4096
        || text.contains('\\')
        || text.bytes().any(|byte| byte.is_ascii_control())
    {
        return Err(Error::Unavailable);
    }
    let has_credentials = std::cell::Cell::new(false);
    let violation = |violation| {
        if matches!(violation, url::SyntaxViolation::EmbeddedCredentials) {
            has_credentials.set(true);
        }
    };
    let mut url = Url::options()
        .base_url(previous)
        .syntax_violation_callback(Some(&violation))
        .parse(text)
        .map_err(|_| Error::Unavailable)?;
    if has_credentials.get()
        || url.scheme() != "https"
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.as_str().len() > 4096
    {
        return Err(Error::Unavailable);
    }
    if let Some(domain) = url.domain() {
        let host = domain.trim_end_matches('.');
        if host.is_empty() || host == "localhost" || host.ends_with(".localhost") {
            return Err(Error::Unavailable);
        }
    }
    url.set_fragment(None);
    Ok(url)
}

async fn selected_addresses<F>(
    host: &str,
    lookup: impl FnOnce(String) -> F,
) -> Result<Vec<SocketAddr>>
where
    F: Future<Output = Result<Vec<SocketAddr>>>,
{
    let addresses = if let Ok(address) = host.parse::<IpAddr>() {
        vec![SocketAddr::new(address, 443)]
    } else {
        lookup(host.to_owned()).await?
    };
    if addresses.is_empty()
        || !addresses
            .iter()
            .all(|address| address.port() == 443 && public(address.ip()))
    {
        return Err(Error::Unavailable);
    }
    Ok(addresses)
}

fn public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => public_v4(ip),
        IpAddr::V6(ip) => {
            if let Some(mapped) = ip.to_ipv4_mapped() {
                return public_v4(mapped);
            }
            let [first, second, third, ..] = ip.segments();
            if first & 0xe000 != 0x2000
                || first == 0x2001 && (second < 0x0200 || second == 0x0db8)
                || first == 0x3fff && second & 0xf000 == 0
            {
                return false;
            }
            if first == 0x2002 {
                let [high, low] = second.to_be_bytes();
                let [mid, last] = third.to_be_bytes();
                return public_v4(Ipv4Addr::new(high, low, mid, last));
            }
            true
        }
    }
}

fn public_v4(address: Ipv4Addr) -> bool {
    !matches!(
        address.octets(),
        [0 | 10 | 127 | 224..=255, ..]
            | [100, 64..=127, ..]
            | [169, 254, ..]
            | [172, 16..=31, ..]
            | [192, 0, 0 | 2, _]
            | [192, 88, 99, _]
            | [192, 168, ..]
            | [198, 18 | 19, ..]
            | [198, 51, 100, _]
            | [203, 0, 113, _]
    )
}

fn client_config(roots: RootCertStore) -> Result<Arc<ClientConfig>> {
    if roots.is_empty() {
        return Err(Error::Unavailable);
    }
    let config =
        ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(|_| Error::Internal)?
            .with_root_certificates(roots)
            .with_no_client_auth();
    Ok(Arc::new(config))
}

async fn connect(
    tls: &TlsConnector,
    host: &str,
    addresses: &[SocketAddr],
) -> Result<tokio_rustls::client::TlsStream<TcpStream>> {
    let name = ServerName::try_from(host.to_owned()).map_err(|_| Error::Unavailable)?;
    for &address in addresses {
        if let Ok(tcp) = TcpStream::connect(address).await
            && let Ok(stream) = tls.connect(name.clone(), tcp).await
        {
            return Ok(stream);
        }
    }
    Err(Error::Unavailable)
}

enum Hop {
    Redirect(Url),
    Image(Format),
}

async fn exchange(
    socket: impl AsyncRead + AsyncWrite + Unpin,
    url: &Url,
    body: &mut Vec<u8>,
    reservation: &mut Reservation,
) -> Result<Hop> {
    let target = &url[url::Position::BeforePath..url::Position::AfterQuery];
    let request = Request::get(target)
        .header(header::HOST, url.host_str().ok_or(Error::Unavailable)?)
        .header(header::ACCEPT, ACCEPTED_IMAGES)
        .header(header::USER_AGENT, "sodashitsu-ask")
        .header(header::ACCEPT_ENCODING, "identity")
        .header(header::CONNECTION, "close")
        .body(Body::empty())
        .map_err(|_| Error::Unavailable)?;
    let (mut sender, connection) = http1::Builder::new()
        .max_buf_size(RESPONSE_BUFFER_BYTES)
        .handshake(TokioIo::new(socket))
        .await
        .map_err(|_| Error::Unavailable)?;
    let receive = async {
        let response = sender
            .send_request(request)
            .await
            .map_err(|_| Error::Unavailable)?;
        ingest(url, response, body, reservation).await
    };
    tokio::pin!(connection);
    tokio::pin!(receive);
    tokio::select! { biased;
        result = &mut receive => result,
        result = &mut connection => {
            result.map_err(|_| Error::Unavailable)?;
            receive.await
        }
    }
}

async fn ingest(
    url: &Url,
    response: Response<Incoming>,
    body: &mut Vec<u8>,
    reservation: &mut Reservation,
) -> Result<Hop> {
    let status = response.status();
    let headers = response.headers();
    if matches!(
        status,
        StatusCode::MOVED_PERMANENTLY
            | StatusCode::FOUND
            | StatusCode::SEE_OTHER
            | StatusCode::TEMPORARY_REDIRECT
            | StatusCode::PERMANENT_REDIRECT
    ) {
        let location = headers
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .ok_or(Error::Unavailable)?;
        return checked_url(location, Some(url)).map(Hop::Redirect);
    }
    if status != StatusCode::OK
        || headers
            .get(header::CONTENT_ENCODING)
            .is_some_and(|value| !value.as_bytes().eq_ignore_ascii_case(b"identity"))
    {
        return Err(Error::Unavailable);
    }
    let mime = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .ok_or(Error::Unavailable)?;
    let mime = mime
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let format = Format::from_mime(&mime)
        .filter(|format| format.image())
        .ok_or(Error::Unavailable)?;
    if let Some(bytes) = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
    {
        let bytes = usize::try_from(bytes).map_err(|_| Error::InvalidInput)?;
        reservation.grow(bytes, FILE_BYTES)?;
        body.try_reserve_exact(bytes).map_err(|_| Error::Busy)?;
    }
    let mut incoming = Body::new(response.into_body()).into_data_stream();
    while let Some(bytes) = incoming.next().await {
        let bytes = bytes.map_err(|_| Error::Unavailable)?;
        local::append(body, &bytes, reservation, FILE_BYTES)?;
    }
    if image_or_audio(body) != Some(format) {
        return Err(Error::Unavailable);
    }
    reservation.shrink(body.len());
    Ok(Hop::Image(format))
}

#[cfg(test)]
mod tests;
