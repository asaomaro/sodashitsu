//! Copy one conversation, then report the confirmed effects of each public write.
use super::{
    Args,
    socket::{CallError, Method, Socket},
    target::{Source, Target},
};
use crate::{Failure, machines::Server};
use reqwest::Method as HttpMethod;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sodashitsu_protocol::agent_transfer::{
    ExportOffer, FINISH_TIME, Install, InstallResult, Manifest, READ_TIME, Read, ReadPart,
    START_TIME, Start, TRANSFER_LIFETIME, TRANSFER_PARTS_PER_SECOND, UploadReceipt,
    verify_chunk_ack,
};
use std::time::Duration;
use tokio::time::{Instant, sleep_until, timeout_at};

const PART_INTERVAL: Duration =
    Duration::from_millis(1000_u64.div_ceil(TRANSFER_PARTS_PER_SECOND as u64));

pub(super) struct Outcome {
    pub value: Value,
    pub code: u8,
}

#[derive(Clone, Copy)]
enum Stage {
    Read,
    Chunk,
    Source,
    Finish,
    Install,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Self::Read => "export_read",
            Self::Chunk => "import_chunk",
            Self::Source => "source_report",
            Self::Finish => "import_finish",
            Self::Install => "import_install",
        }
    }
    fn issue(self, failure: CallError) -> Issue {
        Issue {
            stage: self,
            failure,
        }
    }
}

struct Issue {
    stage: Stage,
    failure: CallError,
}

impl Issue {
    fn outcome(self, mut result: Map<String, Value>) -> Outcome {
        let mut archive = "not_requested";
        let mut install = "not_requested";
        let code = match self.stage {
            Stage::Finish => {
                let (effect, code) = public_failure(&self.failure);
                archive = effect;
                code
            }
            Stage::Install => {
                archive = "confirmed";
                let (effect, code) = public_failure(&self.failure);
                install = effect;
                code
            }
            _ => failure_code(&self.failure),
        };
        result.extend([
            ("status".into(), json!("failed")),
            ("stage".into(), json!(self.stage.name())),
            ("archive_status".into(), json!(archive)),
            ("install_status".into(), json!(install)),
            ("error".into(), json!({"code":code})),
        ]);
        Outcome {
            value: Value::Object(result),
            code: 1,
        }
    }
}

fn failure_code(failure: &CallError) -> &str {
    match failure {
        CallError::Unsent => "not_sent",
        CallError::Transport => "transport_error",
        CallError::InvalidReply => "invalid_reply",
        CallError::Rejected(code) => code,
    }
}

fn public_failure(failure: &CallError) -> (&'static str, &str) {
    match failure {
        CallError::Unsent => ("not_requested", "not_sent"),
        CallError::Rejected(code) if code == "transfer_result_unknown" => ("unknown", code),
        CallError::Rejected(code) if code == "transfer_sync_unknown" => ("sync_unknown", code),
        CallError::Rejected(code)
            if matches!(
                code.as_str(),
                "invalid_request"
                    | "authentication_required"
                    | "agent_not_found"
                    | "agent_changed"
                    | "capacity"
                    | "agent_cancelled"
                    | "unavailable"
                    | "transfer_timeout"
                    | "transfer_unsupported"
            ) =>
        {
            ("rejected", code)
        }
        _ => ("unknown", "transport_unknown"),
    }
}

fn early(stage: &str, failure: CallError) -> Failure {
    let code = failure_code(&failure);
    if code == "authentication_required" {
        return crate::client::unauthorized();
    }
    Failure {
        name: "HandoffStartFailed",
        message: format!("{stage}: {code}"),
        code: 1,
    }
}

pub(super) async fn perform(args: Args) -> Result<Outcome, Failure> {
    let server = Server::connect(args.url, args.ca_file).await?;
    let source = args.source.reported(&server).await?;
    let target = Target::select(&server, args.machine, args.workspace).await?;
    let origin = server.origin();
    let mut outgoing =
        Socket::connect(server.request(HttpMethod::GET, "api/v1/ws")?, &origin).await?;
    let mut incoming = Socket::connect(
        server.request(HttpMethod::GET, &target.scope.socket_route())?,
        &origin,
    )
    .await?;
    let deadline = Instant::now() + TRANSFER_LIFETIME;
    let offered = outgoing
        .call(
            Method::ExportStart,
            json!({"workspace_id":source.workspace_id,"pane_id":source.pane_id,
            "run_id":source.run_id,"kind":source.engine.as_str(),"session_id":source.session_id}),
            within(deadline, START_TIME),
        )
        .await
        .map_err(|error| early("export_start", error))?;
    let offer = ExportOffer::parse(offered, &source)
        .map_err(|_| early("export_start", CallError::InvalidReply))?;
    let reply = incoming
        .call(
            Method::ImportStart,
            import_params(&target, &offer),
            within(deadline, START_TIME),
        )
        .await
        .map_err(|error| early("import_start", error))?;
    let receipt = UploadReceipt::parse(reply, offer.manifest.source_pane_id)
        .map_err(|_| early("import_start", CallError::InvalidReply))?;
    let flow = Flow {
        outgoing,
        incoming,
        offer,
        receipt,
        target,
        deadline,
    };
    Ok(flow.complete(&server, args.source, &source).await)
}

fn import_params(target: &Target, offer: &ExportOffer) -> Value {
    json!({"workspace_id":target.workspace,"expected_folder":target.folder,"meta":offer.meta})
}

fn within(deadline: Instant, request: Duration) -> Instant {
    deadline.min(Instant::now() + request)
}

struct Flow {
    outgoing: Socket,
    incoming: Socket,
    offer: ExportOffer,
    receipt: UploadReceipt,
    target: Target,
    deadline: Instant,
}

impl Flow {
    async fn complete(mut self, server: &Server, selector: Source, source: &Start) -> Outcome {
        let mut result = common_fields(&self.target, &self.offer.manifest, &self.receipt);
        match self.publish(server, selector, source).await {
            Ok(details) => {
                result.extend(details);
                Outcome {
                    value: Value::Object(result),
                    code: 0,
                }
            }
            Err(issue) => issue.outcome(result),
        }
    }

    async fn publish(
        &mut self,
        server: &Server,
        selector: Source,
        source: &Start,
    ) -> Result<Map<String, Value>, Issue> {
        self.copy().await?;
        let latest = timeout_at(self.deadline, selector.reported(server))
            .await
            .map_err(|_| Stage::Source.issue(CallError::Transport))?
            .map_err(|failure| Stage::Source.issue(report_failure(failure)))?;
        if latest.engine != source.engine || latest.session_id != source.session_id {
            return Err(Stage::Source.issue(CallError::Rejected("agent_changed".into())));
        }
        let reply = self
            .incoming
            .call(
                Method::ImportFinish,
                json!({"id":self.receipt.id}),
                within(self.deadline, FINISH_TIME),
            )
            .await
            .map_err(|failure| Stage::Finish.issue(failure))?;
        self.receipt
            .verify_finish(reply)
            .map_err(|_| Stage::Finish.issue(CallError::InvalidReply))?;
        let mut params = import_params(&self.target, &self.offer);
        params["receipt_id"] = json!(self.receipt.id);
        params["require_current_receipt"] = json!(true);
        let request =
            Install::parse(params.clone()).map_err(|_| Stage::Install.issue(CallError::Unsent))?;
        let reply = self
            .incoming
            .call(
                Method::ImportInstall,
                params,
                within(self.deadline, FINISH_TIME),
            )
            .await
            .map_err(|failure| Stage::Install.issue(failure))?;
        let parsed = InstallResult::parse(reply, &request)
            .map_err(|_| Stage::Install.issue(CallError::InvalidReply))?;
        let details = parsed
            .value(&request)
            .map_err(|_| Stage::Install.issue(CallError::InvalidReply))?;
        let Value::Object(fields) = details else {
            return Err(Stage::Install.issue(CallError::InvalidReply));
        };
        Ok(fields)
    }

    async fn copy(&mut self) -> Result<(), Issue> {
        let mut digest = Sha256::new();
        let mut next_read = Instant::now();
        let mut next_write = next_read;
        let manifest = &self.offer.manifest;
        let resources = std::iter::once((None, manifest.bytes)).chain(
            manifest
                .memories
                .iter()
                .map(|memory| (Some(memory.name.clone()), memory.bytes)),
        );
        for (memory, total) in resources {
            let mut position = Read {
                id: self.offer.id,
                offset: 0,
                memory,
            };
            while position.offset < total {
                self.deadline_gate(next_read, Stage::Read).await?;
                let mut params = json!({"id":position.id,"offset":position.offset});
                if let Some(memory) = &position.memory {
                    params["memory"] = json!(memory.as_str());
                }
                let response = self
                    .outgoing
                    .call(
                        Method::ExportRead,
                        params.clone(),
                        within(self.deadline, READ_TIME),
                    )
                    .await
                    .map_err(|failure| Stage::Read.issue(failure))?;
                next_read = Instant::now() + PART_INTERVAL;
                let part = ReadPart::parse(response, &position, total)
                    .map_err(|_| Stage::Read.issue(CallError::InvalidReply))?;
                if position.memory.is_none() {
                    digest.update(&part.bytes);
                }
                let next_offset = position.offset + part.bytes.len() as u64;
                drop(part.bytes);
                self.deadline_gate(next_write, Stage::Chunk).await?;
                params["id"] = json!(self.receipt.id);
                params["data"] = json!(part.encoded);
                let acknowledged = self
                    .incoming
                    .call(
                        Method::ImportChunk,
                        params,
                        within(self.deadline, READ_TIME),
                    )
                    .await
                    .map_err(|failure| Stage::Chunk.issue(failure))?;
                next_write = Instant::now() + PART_INTERVAL;
                verify_chunk_ack(acknowledged, next_offset)
                    .map_err(|_| Stage::Chunk.issue(CallError::InvalidReply))?;
                position.offset = next_offset;
            }
        }
        if <[u8; 32]>::from(digest.finalize()) != manifest.sha256 {
            return Err(Stage::Read.issue(CallError::InvalidReply));
        }
        Ok(())
    }

    async fn deadline_gate(&self, next: Instant, stage: Stage) -> Result<(), Issue> {
        let now = Instant::now();
        if now.max(next) >= self.deadline {
            return Err(stage.issue(CallError::Unsent));
        }
        if next > now {
            sleep_until(next).await;
        }
        Ok(())
    }
}

fn report_failure(failure: Failure) -> CallError {
    match failure.name {
        "HandoffSourceChanged" | "HandoffSourceUnsupported" => {
            CallError::Rejected("agent_changed".into())
        }
        "AuthenticationError" => CallError::Rejected("authentication_required".into()),
        _ => CallError::InvalidReply,
    }
}

fn common_fields(
    target: &Target,
    manifest: &Manifest,
    receipt: &UploadReceipt,
) -> Map<String, Value> {
    [
        ("machine_id", json!(target.machine)),
        ("workspace_id", json!(target.workspace)),
        ("project_dir", json!(target.folder)),
        ("kind", json!(manifest.engine.as_str())),
        ("session_id", json!(manifest.session_id)),
        ("receipt_id", json!(receipt.id)),
        ("directory", json!(receipt.directory)),
        ("warnings", json!(manifest.warnings)),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .collect()
}

#[cfg(test)]
mod tests;
