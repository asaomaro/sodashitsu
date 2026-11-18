//! Metadata derived from the actual Source, only initially and on publication.
use super::{
    super::{Error, Result, Shared},
    realm::Actor,
    stream::MuxStream,
};
use serde::Serialize;
use sodashitsu_domain::SessionDocument;
use sodashitsu_machines::control::Role;
use std::{sync::Arc, time::Duration};
use tokio::io::AsyncWriteExt;
const BYTES: usize = 32768;
#[derive(Serialize)]
struct Workspace<'a> {
    workspace_id: uuid::Uuid,
    label: &'a str,
    label_truncated: bool,
    tab_count: usize,
    pane_count: usize,
}
fn encode(document: &SessionDocument) -> Result<Vec<u8>> {
    let all = &document.snapshot().workspaces;
    let candidates = all.iter().take(64).map(|w| {
        let mut end = w.label.len().min(256);
        while !w.label.is_char_boundary(end) {
            end -= 1;
        }
        Workspace {
            workspace_id: w.id,
            label: &w.label[..end],
            label_truncated: end != w.label.len(),
            tab_count: w.tabs.len(),
            pane_count: w.tabs.iter().map(|t| t.panes.len()).sum(),
        }
    });
    let mut workspaces = Vec::new();
    let mut used = 64;
    for row in candidates {
        let len = serde_json::to_vec(&row).map_err(|_| Error::Internal)?.len();
        if used + len + 1 > BYTES {
            break;
        }
        used += len + 1;
        workspaces.push(row);
    }
    let truncated = workspaces.len() != all.len();
    let bytes = serde_json::to_vec(
        &serde_json::json!({ "version": 1, "workspaces": workspaces, "truncated": truncated }),
    )
    .map_err(|_| Error::Internal)?;
    if bytes.len() > BYTES {
        return Err(Error::ObservationLimit);
    }
    Ok(bytes)
}
pub(super) async fn run(mut stream: MuxStream, shared: Arc<Shared>, actor: Actor) -> Result<()> {
    if actor.role() != Role::Summary {
        return Err(Error::Unauthorized);
    }
    let mut source = shared.panes.source().changed();
    let mut status = shared.clients.subscribe();
    let mut cancelled = actor.cancelled();
    let closed = stream.when_closed();
    tokio::pin!(closed);
    loop {
        if !actor.current() || shared.clients.status() != super::super::lifecycle::Status::Running {
            return Err(Error::Closed);
        }
        let bytes = encode(&source.borrow_and_update().clone())?;
        let write = async {
            stream
                .write_all(&(bytes.len() as u32).to_be_bytes())
                .await?;
            stream.write_all(&bytes).await?;
            stream.flush().await
        };
        tokio::select! { biased;
            _ = status.changed() => return Err(Error::Closed),
            _ = cancelled.changed() => return Err(Error::Closed),
            _ = &mut closed => return Err(Error::Closed),
            result = tokio::time::timeout(Duration::from_secs(5), write) => {
                result.map_err(|_| Error::Unavailable)?.map_err(|_| Error::Unavailable)?;
            }
        }
        tokio::select! { biased;
            _ = status.changed() => return Err(Error::Closed),
            _ = cancelled.changed() => return Err(Error::Closed),
            _ = &mut closed => return Err(Error::Closed),
            result = source.changed() => if result.is_err() { return Err(Error::Closed); },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_domain::{Snapshot, Workspace};
    #[test]
    fn summary_utf8_and_json_escaping_stay_inside_actual_32k_wire_bound() {
        let mut snapshot = Snapshot::empty(1);
        for _ in 0..64 {
            let mut w = Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
            w.label = "あ".repeat(100);
            snapshot.workspaces.push(w);
        }
        let document = SessionDocument::new(snapshot.clone()).unwrap();
        let bytes = encode(&document).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(bytes.len() <= 32768);
        assert_eq!(value["workspaces"].as_array().unwrap().len(), 64);
        assert_eq!(value["truncated"], false);
        assert_eq!(value["workspaces"][0]["label_truncated"], true);
        assert_eq!(value["workspaces"][0]["label"].as_str().unwrap().len(), 255);
        for w in &mut snapshot.workspaces {
            w.label = "\u{1}".repeat(256);
        }
        let bytes = encode(&SessionDocument::new(snapshot).unwrap()).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(bytes.len() <= 32768);
        assert!(value["workspaces"].as_array().unwrap().len() < 64);
        assert_eq!(value["truncated"], true);
    }
}
