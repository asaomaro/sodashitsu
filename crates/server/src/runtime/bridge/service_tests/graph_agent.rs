use super::*;
use sodashitsu_protocol::graph_agent::{FRAME_BYTES, Request, Response};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn send(stream: &mut crate::runtime::bridge::stream::MuxStream, request: Request) {
    let bytes = serde_json::to_vec(&request).unwrap();
    stream
        .write_all(&(bytes.len() as u32).to_be_bytes())
        .await
        .unwrap();
    stream.write_all(&bytes).await.unwrap();
    stream.flush().await.unwrap();
}
async fn receive(stream: &mut crate::runtime::bridge::stream::MuxStream) -> Response {
    let len = stream.read_u32().await.unwrap() as usize;
    assert!(len <= FRAME_BYTES);
    let mut bytes = vec![0; len];
    stream.read_exact(&mut bytes).await.unwrap();
    Response::parse(&bytes).unwrap()
}

#[tokio::test]
async fn graph_agent_role_is_isolated_and_catalog_uses_actual_b_source() {
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let terminal = connection.realm(Role::TerminalClient).await;
    let graph = connection.realm(Role::GraphAgent).await;
    assert!(matches!(
        connection
            .try_open(terminal.realm_id, ChannelKind::GraphAgent)
            .await,
        Err(ErrorCode::Unauthorized)
    ));
    assert!(matches!(
        connection.try_open(graph.realm_id, ChannelKind::Ws).await,
        Err(ErrorCode::Unauthorized)
    ));
    let mut stream = connection
        .open(graph.realm_id, ChannelKind::GraphAgent)
        .await;
    send(&mut stream, Request::Catalog { request_id: 1 }).await;
    let Response::Catalog {
        request_id: 1,
        sequence: 1,
        panes,
        ..
    } = receive(&mut stream).await
    else {
        panic!("catalog reply")
    };
    assert!(
        panes
            .iter()
            .any(|pane| pane.workspace_id == f.f.workspace && pane.pane_id == f.f.pane)
    );
    let response = f.f.client.post(format!("{}/api/v1/workspace-operations", f.f.server.url()))
        .header("cookie", &f.f.cookie).json(&serde_json::json!({"op":"add_tab","workspace_id":f.f.workspace,"cwd":f.f.root.to_str().unwrap(),"shell":"/bin/cat"})).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let mut byte = [0u8; 1];
    let closed = tokio::time::timeout(std::time::Duration::from_secs(5), stream.read(&mut byte))
        .await
        .unwrap();
    assert!(closed.is_err() || matches!(closed, Ok(0)));
    drop(stream);
    connection.finish().await;
    f.finish().await;
}

#[tokio::test]
async fn watched_catalog_reuses_lane_after_actual_source_change() {
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let graph = connection.realm(Role::GraphAgent).await;
    let mut stream = connection
        .open(graph.realm_id, ChannelKind::GraphAgent)
        .await;
    send(&mut stream, Request::WatchCatalog { request_id: 7 }).await;
    let Response::Catalog {
        request_id: 7,
        sequence: 1,
        panes,
        ..
    } = receive(&mut stream).await
    else {
        panic!("first catalog")
    };
    assert!(panes.iter().any(|pane| pane.pane_id == f.f.pane));
    send(
        &mut stream,
        Request::CatalogAck {
            request_id: 7,
            sequence: 1,
        },
    )
    .await;
    let response = f.f.client.post(format!("{}/api/v1/workspace-operations", f.f.server.url()))
        .header("cookie", &f.f.cookie).json(&serde_json::json!({"op":"add_tab","workspace_id":f.f.workspace,"cwd":f.f.root.to_str().unwrap(),"shell":"/bin/cat"})).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let next = tokio::time::timeout(std::time::Duration::from_secs(5), receive(&mut stream))
        .await
        .unwrap();
    let Response::Catalog {
        request_id: 7,
        sequence: 2,
        panes: next_panes,
        ..
    } = next
    else {
        panic!("next catalog")
    };
    assert!(next_panes.len() > panes.len());
    send(
        &mut stream,
        Request::CatalogAck {
            request_id: 7,
            sequence: 2,
        },
    )
    .await;
    drop(stream);
    connection.finish().await;
    f.finish().await;
}

// A reader that is finished with a catalog must be able to retire its stream
// without waiting for another source change or terminating the physical link.
#[tokio::test]
async fn catalog_channels_retire_after_peer_half_close_without_source_change() {
    let f = Fixture::new().await;
    let mut connection = f.connection().await;
    let graph = connection.realm(Role::GraphAgent).await;
    for watched in [false, true] {
        let mut stream = connection
            .open(graph.realm_id, ChannelKind::GraphAgent)
            .await;
        let request = if watched {
            Request::WatchCatalog { request_id: 7 }
        } else {
            Request::Catalog { request_id: 7 }
        };
        send(&mut stream, request).await;
        assert!(matches!(
            receive(&mut stream).await,
            Response::Catalog {
                request_id: 7,
                sequence: 1,
                ..
            }
        ));
        if watched {
            send(
                &mut stream,
                Request::CatalogAck {
                    request_id: 7,
                    sequence: 1,
                },
            )
            .await;
        }
        let retired = stream.retired();
        drop(stream);
        assert!(
            tokio::time::timeout(std::time::Duration::from_secs(5), retired)
                .await
                .unwrap()
        );
        assert!(connection.handle.status().borrow().is_none());
    }
    // A fresh actual channel also confirms that this was channel retirement,
    // not a physical connection failure.
    let mut stream = connection
        .open(graph.realm_id, ChannelKind::GraphAgent)
        .await;
    send(&mut stream, Request::Catalog { request_id: 8 }).await;
    assert!(matches!(
        receive(&mut stream).await,
        Response::Catalog { request_id: 8, .. }
    ));
    drop(stream);
    connection.finish().await;
    f.finish().await;
}
