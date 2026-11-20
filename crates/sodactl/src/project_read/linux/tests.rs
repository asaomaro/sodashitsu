use super::*;
use sodashitsu_protocol::pane_invocation::{Capability, Target};
use sodashitsu_workspace_files::{Text, Version, limits, pane_edit};
use std::{
    ffi::OsString,
    os::{linux::net::SocketAddrExt, unix::net},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::UnixListener,
};

const DOCUMENT: &str = "3aca9f7e-b179-4c0f-b9b7-5c3bc09b6eba";

fn write_args() -> Vec<OsString> {
    [
        "file",
        "write",
        "--path",
        "note.md",
        "--document-id",
        DOCUMENT,
        "--version",
        Version::of(b"original").as_str(),
    ]
    .into_iter()
    .map(OsString::from)
    .collect()
}

#[test]
fn edit_cli_checks_stdin_before_connecting_and_keeps_exact_bytes() {
    let mut args = write_args();
    for bytes in [b"".as_slice(), "日本語\r\n".as_bytes()] {
        let query = Query::parse(&args, bytes).unwrap();
        let Query::Edit(pane_edit::Request::Save { text, .. }) = query else {
            panic!("expected a save request");
        };
        assert_eq!(text.as_str().as_bytes(), bytes);
    }
    let max = vec![b'x'; limits::TEXT_BYTES];
    assert!(Query::parse(&args, &max[..]).is_ok());
    let oversized = vec![b'x'; limits::TEXT_BYTES + 1];
    for bytes in [&oversized[..], b"\xff".as_slice(), b"\0".as_slice()] {
        assert_eq!(Query::parse(&args, bytes).err().unwrap().code, 2);
    }
    args.extend(["--path", "alternate"].into_iter().map(OsString::from));
    assert_eq!(
        Query::parse(&args, b"unused".as_slice())
            .err()
            .unwrap()
            .code,
        2
    );

    let normal = ["file", "read", "--path", "note.md"].map(OsString::from);
    assert!(matches!(
        Query::parse(&normal, b"".as_slice()).unwrap(),
        Query::Read(_)
    ));
    let edit = ["file", "read", "--path", "note.md", "--edit"].map(OsString::from);
    assert!(matches!(
        Query::parse(&edit, b"".as_slice()).unwrap(),
        Query::Edit(pane_edit::Request::Read(_))
    ));
}

#[tokio::test]
async fn a_local_refusal_differs_from_a_lost_save_reply() {
    for rejection in [Some(Rejection::StalePane), Some(Rejection::Conflict), None] {
        let socket_name = format!(
            "soda-edit-client-test-{}",
            sodashitsu_domain::new_id().unwrap()
        );
        let address = net::SocketAddr::from_abstract_name(socket_name.as_bytes()).unwrap();
        let listener = net::UnixListener::bind_addr(&address).unwrap();
        listener.set_nonblocking(true).unwrap();
        let listener = UnixListener::from_std(listener).unwrap();
        let address = SocketAddr::from(address);
        let args = write_args();
        let query = Query::parse(&args, b"draft".as_slice()).unwrap();
        let body = query.encode().unwrap();
        let mut request = Request::status(
            Target {
                pane_id: sodashitsu_domain::new_id().unwrap(),
                run_id: sodashitsu_domain::new_id().unwrap(),
            },
            Capability::new([17; 32]),
        );
        request.operation = query.operation();
        let host = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let (recv, mut send) = stream.split();
            let mut recv = BufReader::new(recv);
            let mut header = Vec::new();
            recv.read_until(b'\n', &mut header).await.unwrap();
            let request = Request::parse(&header).unwrap();
            if rejection == Some(Rejection::StalePane) {
                send.write_all(&Reply::Rejected(Rejection::StalePane).encode())
                    .await
                    .unwrap();
                let mut trailing = Vec::new();
                recv.read_to_end(&mut trailing).await.unwrap();
                assert!(trailing.is_empty());
                return;
            }
            send.write_all(&Reply::Running(request.target).encode())
                .await
                .unwrap();
            let mut body = Vec::new();
            recv.read_until(b'\n', &mut body).await.unwrap();
            assert!(matches!(
                pane_edit::Request::parse(pane_edit::Kind::Save, &body),
                Some(pane_edit::Request::Save { text, .. }) if text == Text::parse("draft").unwrap()
            ));
            if let Some(rejection) = rejection {
                send.write_all(&Reply::Rejected(rejection).encode())
                    .await
                    .unwrap();
            }
        });
        let result = exchange(&query, &address, &request, &body)
            .await
            .unwrap_err();
        assert_eq!(result.code, 1);
        assert_eq!(result.name, "ProjectEditError");
        assert_eq!(
            result.message,
            rejection.unwrap_or(Rejection::OutcomeUnknown).code()
        );
        host.await.unwrap();
    }
}
