use super::*;
use crate::runtime::questions::media::{
    budget::ServerBudget,
    tests::{PNG, Temp, WAIT, slot},
};
use rustls::{
    ServerConfig,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use std::{fs, process::Command};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::oneshot,
};
use tokio_rustls::{TlsAcceptor, server::TlsStream};

const HOST: &str = "question-image.test";
const ORIGIN: &str = "https://question-image.test";

fn tls(directory: &Temp) -> (TlsAcceptor, TlsConnector) {
    let openssl = |args: &[&str]| {
        let result = Command::new("openssl")
            .args(args)
            .current_dir(&directory.0)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "could not generate isolated TLS fixture"
        );
    };
    openssl(&[
        "req",
        "-x509",
        "-newkey",
        "ec",
        "-pkeyopt",
        "ec_paramgen_curve:P-256",
        "-nodes",
        "-days",
        "2",
        "-subj",
        "/CN=Soda question test CA",
        "-keyout",
        "ca.key",
        "-out",
        "ca.pem",
    ]);
    openssl(&[
        "req",
        "-new",
        "-newkey",
        "ec",
        "-pkeyopt",
        "ec_paramgen_curve:P-256",
        "-nodes",
        "-subj",
        "/CN=question-image.test",
        "-keyout",
        "server.key",
        "-out",
        "server.csr",
    ]);
    fs::write(
        directory.0.join("extensions"),
        "subjectAltName=DNS:question-image.test\nextendedKeyUsage=serverAuth\n",
    )
    .unwrap();
    openssl(&[
        "x509",
        "-req",
        "-in",
        "server.csr",
        "-CA",
        "ca.pem",
        "-CAkey",
        "ca.key",
        "-CAcreateserial",
        "-days",
        "2",
        "-extfile",
        "extensions",
        "-out",
        "server.pem",
    ]);
    let server =
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from_pem_file(directory.0.join("server.pem")).unwrap()],
                PrivateKeyDer::from_pem_file(directory.0.join("server.key")).unwrap(),
            )
            .unwrap();
    let mut roots = RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_file(directory.0.join("ca.pem")).unwrap())
        .unwrap();
    (
        TlsAcceptor::from(Arc::new(server)),
        TlsConnector::from(client_config(roots).unwrap()),
    )
}

async fn request(stream: &mut TlsStream<TcpStream>) -> String {
    let mut request = Vec::new();
    let mut buffer = [0; 1024];
    while !request.ends_with(b"\r\n\r\n") {
        let size = stream.read(&mut buffer).await.unwrap();
        assert!(size > 0);
        assert!(request.len() + size <= 8192);
        request.extend_from_slice(&buffer[..size]);
    }
    String::from_utf8(request).unwrap().to_ascii_lowercase()
}

async fn public_lookup(host: String) -> Result<Vec<SocketAddr>> {
    assert_eq!(host, HOST);
    Ok(vec!["1.1.1.1:443".parse().unwrap()])
}

#[tokio::test]
async fn rejects_nonpublic_or_mixed_addresses_and_parses_urls_conservatively() {
    for ip in [
        "0.0.0.0",
        "10.0.0.1",
        "100.64.0.1",
        "127.0.0.1",
        "169.254.169.254",
        "172.31.0.2",
        "192.168.0.1",
        "192.0.2.1",
        "198.18.0.1",
        "198.51.100.1",
        "203.0.113.1",
        "224.0.0.1",
        "::",
        "::127.0.0.1",
        "::ffff:192.168.1.100",
        "fc00::1",
        "fe80::1",
        "ff02::1",
        "64:ff9b::7f00:1",
        "2001:db8::1",
        "2001::1",
        "2002:0a00:0001::1",
        "3fff:f00::1",
    ] {
        assert!(!public(ip.parse().unwrap()), "{ip}");
    }
    for ip in [
        "8.8.8.8",
        "1.1.1.1",
        "::ffff:8.8.8.8",
        "2606:4700:4700::1111",
        "2002:0808:0808::1",
    ] {
        assert!(public(ip.parse().unwrap()), "{ip}");
    }
    assert!(matches!(
        selected_addresses(HOST, |_| async {
            Ok(vec![
                "1.1.1.1:443".parse().unwrap(),
                "[::ffff:10.0.0.1]:443".parse().unwrap(),
            ])
        })
        .await,
        Err(Error::Unavailable)
    ));
    assert!(matches!(
        selected_addresses(HOST, |_| async { Ok(vec![]) }).await,
        Err(Error::Unavailable)
    ));
    assert!(matches!(
        selected_addresses("127.0.0.1", |_| async {
            panic!("literal went through DNS")
        })
        .await,
        Err(Error::Unavailable)
    ));
    assert_eq!(
        selected_addresses(HOST, |host| async move {
            assert_eq!(host, HOST);
            Ok(vec![
                "1.1.1.1:443".parse().unwrap(),
                "[2606:4700:4700::1111]:443".parse().unwrap(),
            ])
        })
        .await
        .unwrap()
        .len(),
        2
    );
    for url in [
        "http://example.invalid",
        "https://example.invalid:444",
        "https://u:p@example.invalid",
        "https://@example.invalid",
        "https:///@example.invalid",
        "https://localhost./",
        "https://sub.localhost/",
        "https:\\example.invalid",
        "https://",
    ] {
        assert!(checked_url(url, None).is_err(), "{url}");
    }
    let bank = ServerBudget::default().question();
    let result = follow(
        "https:///@example.invalid",
        &bank,
        |_| async { panic!("credentials reached DNS") },
        |_, _| async { panic!("credentials reached TCP") },
    )
    .await;
    assert!(matches!(result, Err(Error::Unavailable)));
    let base = checked_url(ORIGIN, None).unwrap();
    assert_eq!(
        checked_url("/img?q=https://other.test/a@b#fragment", Some(&base))
            .unwrap()
            .as_str(),
        "https://question-image.test/img?q=https://other.test/a@b"
    );
}

#[tokio::test]
async fn actual_tls_uses_the_supplied_socket_and_original_hostname_without_credentials() {
    let directory = Temp::new();
    let (acceptor, connector) = tls(&directory);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let pinned = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        assert!(acceptor.accept(stream).await.is_err());
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = acceptor.accept(stream).await.unwrap();
        assert_eq!(stream.get_ref().1.server_name(), Some(HOST));
        let mut response = b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 8\r\nConnection: close\r\n\r\n".to_vec();
        response.extend_from_slice(PNG);
        let received = request(&mut stream).await;
        stream.write_all(&response).await.unwrap();
        let _ = stream.shutdown().await;
        received
    });
    assert!(matches!(
        connect(&connector, "wrong.test", &[pinned]).await,
        Err(Error::Unavailable)
    ));
    let bank = ServerBudget::default().question();
    let expected = format!("{ORIGIN}/path?variant=1");
    let media = timeout_at(
        Instant::now() + WAIT,
        follow(&expected, &bank, public_lookup, |host, addresses| {
            assert_eq!(host, HOST);
            assert_eq!(addresses, ["1.1.1.1:443".parse().unwrap()]);
            async { connect(&connector, HOST, &[pinned]).await }
        }),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(media.body, PNG);
    let actual = server.await.unwrap();
    assert!(actual.starts_with("get /path?variant=1 http/1.1\r\n"));
    assert!(actual.contains("\r\nhost: question-image.test\r\n"));
    assert!(actual.contains("\r\naccept-encoding: identity\r\n"));
    for private in [
        "cookie:",
        "authorization:",
        "proxy-authorization:",
        "referer:",
        "origin:",
    ] {
        assert!(!actual.contains(&format!("\r\n{private}")), "{private}");
    }
}

#[tokio::test]
async fn redirect_rechecks_a_changed_dns_answer_before_opening_another_socket() {
    let directory = Temp::new();
    let (acceptor, connector) = tls(&directory);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let pinned = listener.local_addr().unwrap();
    let served = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = acceptor.accept(stream).await.unwrap();
        assert!(request(&mut stream).await.starts_with("get /start "));
        stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: /next\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
        let _ = stream.shutdown().await;
        listener
    });
    let mut lookups = Vec::new();
    let bank = ServerBudget::default().question();
    let result = timeout_at(
        Instant::now() + WAIT,
        follow(
            &format!("{ORIGIN}/start"),
            &bank,
            |host| {
                lookups.push(host);
                let answer = if lookups.len() == 1 {
                    "1.1.1.1:443"
                } else {
                    "127.0.0.1:443"
                };
                async move { Ok(vec![answer.parse().unwrap()]) }
            },
            |host, addresses| {
                assert_eq!(host, HOST);
                assert_eq!(addresses, ["1.1.1.1:443".parse().unwrap()]);
                async { connect(&connector, HOST, &[pinned]).await }
            },
        ),
    )
    .await
    .unwrap();
    assert!(matches!(result, Err(Error::Unavailable)));
    assert_eq!(lookups, [HOST, HOST]);
    let listener = served.await.unwrap();
    let accepted = std::future::poll_fn(|context| {
        std::task::Poll::Ready(listener.poll_accept(context).is_ready())
    })
    .await;
    assert!(!accepted);
}

#[tokio::test]
async fn blocked_remote_image_is_deduplicated_and_leaves_the_form_prepared() {
    let directory = Temp::new();
    let server = directory.server().await;
    let worker = Workers::default();
    let input = sodashitsu_protocol::pane_question::Definition::parse(br#"{
        "title":"Remote", "questions":[{"id":"q","label":"Pick","type":"single","required":true,"options":[
        {"value":"one","label":"One","image":"https://127.0.0.1/asset.png"},
        {"value":"two","label":"Two","image":"https://127.0.0.1/asset.png"}]}]
    }"#).unwrap().into_parts().1;
    let prepared = worker
        .prepare(input, Instant::now() + WAIT, slot(&server))
        .await
        .unwrap();
    assert_eq!(prepared.presentation.warnings, 1);
    assert!(prepared.presentation.choices.is_empty());
    assert!(prepared.media.is_empty());
    assert!(server.shutdown().await.unwrap().complete);
}

#[tokio::test]
async fn cancellation_drops_the_actual_tls_connection_and_its_partial_reservation() {
    let directory = Temp::new();
    let (acceptor, connector) = tls(&directory);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let pinned = listener.local_addr().unwrap();
    let (first, sent) = oneshot::channel();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = acceptor.accept(stream).await.unwrap();
        let _ = request(&mut stream).await;
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nTransfer-Encoding: chunked\r\n\r\n8\r\n").await.unwrap();
        stream.write_all(PNG).await.unwrap();
        stream.write_all(b"\r\n").await.unwrap();
        first.send(()).unwrap();
        !matches!(stream.read(&mut [0; 1]).await, Ok(n) if n != 0)
    });
    let bank = ServerBudget::default().question();
    let held: Vec<_> = (0..3)
        .map(|index| {
            let mut reservation = bank.reserve();
            reservation
                .grow(
                    FILE_BYTES - if index == 2 { PNG.len() } else { 0 },
                    FILE_BYTES,
                )
                .unwrap();
            reservation
        })
        .collect();
    let job = tokio::spawn({
        let bank = bank.clone();
        async move {
            follow(ORIGIN, &bank, public_lookup, |_, _| async {
                connect(&connector, HOST, &[pinned]).await
            })
            .await
        }
    });
    timeout_at(Instant::now() + WAIT, sent)
        .await
        .unwrap()
        .unwrap();
    timeout_at(Instant::now() + WAIT, async {
        while bank.reserve().grow(1, FILE_BYTES).is_ok() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    job.abort();
    assert!(job.await.is_err());
    assert!(
        timeout_at(Instant::now() + WAIT, server)
            .await
            .unwrap()
            .unwrap()
    );
    bank.reserve().grow(PNG.len(), FILE_BYTES).unwrap();
    drop(held);
}

#[tokio::test]
async fn actual_tls_rejects_declared_and_streamed_size_overflow_and_releases_capacity() {
    let directory = Temp::new();
    let (acceptor, connector) = tls(&directory);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let pinned = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let padding = [0; 64 * 1024];
        for (chunked, count) in [
            (false, FILE_BYTES),
            (false, FILE_BYTES + 1),
            (true, FILE_BYTES + 1),
        ] {
            let (socket, _) = listener.accept().await.unwrap();
            let mut stream = acceptor.accept(socket).await.unwrap();
            let _ = request(&mut stream).await;
            let framing = if chunked {
                "Transfer-Encoding: chunked".to_owned()
            } else {
                format!("Content-Length: {count}")
            };
            stream.write_all(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\n{framing}\r\nConnection: close\r\n\r\n"
            ).as_bytes()).await.unwrap();
            if count == FILE_BYTES || chunked {
                if chunked {
                    stream
                        .write_all(format!("{count:x}\r\n").as_bytes())
                        .await
                        .unwrap();
                }
                stream.write_all(PNG).await.unwrap();
                let mut remaining = count - PNG.len();
                while remaining > 0 {
                    let length = padding.len().min(remaining);
                    stream.write_all(&padding[..length]).await.unwrap();
                    remaining -= length;
                }
                if chunked {
                    let _ = stream.write_all(b"\r\n0\r\n\r\n").await;
                }
            }
            let _ = stream.shutdown().await;
        }
    });
    let bank = ServerBudget::default().question();
    let held: Vec<_> = (0..2)
        .map(|_| {
            let mut part = bank.reserve();
            part.grow(FILE_BYTES, FILE_BYTES).unwrap();
            part
        })
        .collect();
    for exact in [true, false, false] {
        let result = timeout_at(
            Instant::now() + WAIT,
            follow(ORIGIN, &bank, public_lookup, |_, _| async {
                connect(&connector, HOST, &[pinned]).await
            }),
        )
        .await
        .unwrap();
        if exact {
            let media = result.unwrap();
            assert_eq!(media.body.len(), FILE_BYTES);
            assert!(matches!(
                bank.reserve().grow(1, FILE_BYTES),
                Err(Error::InvalidInput)
            ));
        } else {
            assert!(matches!(result, Err(Error::InvalidInput)));
        }
        bank.reserve().grow(FILE_BYTES, FILE_BYTES).unwrap();
    }
    drop(held);
    timeout_at(Instant::now() + WAIT, server)
        .await
        .unwrap()
        .unwrap();
}
