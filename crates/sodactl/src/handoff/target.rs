//! Bind each end of the transfer to the current run or machine scope.
use crate::{
    Failure, client,
    machines::{Scope, Server},
};
use reqwest::{Method, StatusCode};
use serde::Deserialize;
use serde_json::json;
use sodashitsu_domain::SessionDocument;
use sodashitsu_protocol::{
    agent_report::Engine,
    agent_transfer::{MAX_FOLDER_BYTES, Start},
    json::{self as wire, Limits},
    pane_invocation::parse_id,
};
use uuid::Uuid;

const REPORT_BYTES: usize = 24 * 1024;

#[derive(Clone, Copy)]
pub(super) struct Source {
    pub workspace: Uuid,
    pub pane: Uuid,
    pub run: Uuid,
}

impl Source {
    pub(super) async fn reported(self, server: &Server) -> Result<Start, Failure> {
        let response = server
            .request(Method::POST, "api/v1/agents/reported")?
            .json(&json!({"workspace_id":self.workspace,"pane_id":self.pane,"run_id":self.run}))
            .send()
            .await
            .map_err(|_| client::network())?;
        match response.status() {
            StatusCode::UNAUTHORIZED => return Err(client::unauthorized()),
            StatusCode::NOT_FOUND | StatusCode::CONFLICT => return Err(source_changed()),
            StatusCode::OK if client::json_response(&response) => {}
            _ => return Err(client::network()),
        }
        self.decode(&client::response_bytes(response, REPORT_BYTES).await?)
    }

    fn decode(self, data: &[u8]) -> Result<Start, Failure> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Report {
            version: u64,
            workspace_id: String,
            pane_id: String,
            run_id: String,
            status: String,
            agent: Option<Agent>,
        }

        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Agent {
            engine: String,
            session_id: String,
            #[serde(rename = "source")]
            _source: String,
        }

        let value = wire::parse(
            data,
            Limits {
                input_bytes: REPORT_BYTES,
                max_depth: 4,
                max_nodes: 32,
                ..Limits::default()
            },
        )
        .map_err(|_| client::network())?;
        let report: Report = serde_json::from_value(value).map_err(|_| client::network())?;
        if report.version != 1
            || parse_id(&report.workspace_id) != Some(self.workspace)
            || parse_id(&report.pane_id) != Some(self.pane)
            || parse_id(&report.run_id) != Some(self.run)
            || report.status != "reported"
        {
            return Err(source_changed());
        }
        let agent = report.agent.ok_or_else(source_changed)?;
        Ok(Start {
            workspace_id: self.workspace,
            pane_id: self.pane,
            run_id: self.run,
            engine: Engine::parse(&agent.engine).ok_or_else(unsupported_source)?,
            session_id: parse_id(&agent.session_id).ok_or_else(unsupported_source)?,
        })
    }
}

pub(super) fn source_changed() -> Failure {
    Failure {
        name: "HandoffSourceChanged",
        message: "the specified source run has no current transferable report".into(),
        code: 1,
    }
}

fn unsupported_source() -> Failure {
    Failure {
        name: "HandoffSourceUnsupported",
        message: "the current report does not identify a transferable session".into(),
        code: 1,
    }
}

pub(super) struct Target {
    pub machine: Uuid,
    pub workspace: Uuid,
    pub folder: String,
    pub scope: Scope,
}

impl Target {
    pub(super) async fn select(
        server: &Server,
        machine: Uuid,
        workspace: Uuid,
    ) -> Result<Self, Failure> {
        let scope = server.open_scope(machine).await?;
        let state = server.scoped_state(&scope).await?;
        let folder = project_folder(&state, workspace)?;
        Ok(Self {
            machine,
            workspace,
            folder,
            scope,
        })
    }
}

fn project_folder(state: &[u8], workspace: Uuid) -> Result<String, Failure> {
    let folder = SessionDocument::configured_project(state, workspace)
        .map_err(|_| client::network())?
        .ok_or_else(|| Failure::input("the target workspace must have a configured project"))?;
    if !folder.starts_with('/')
        || folder.len() > MAX_FOLDER_BYTES
        || folder.chars().any(char::is_control)
    {
        return Err(Failure::input(
            "the target project must be an absolute Linux path",
        ));
    }
    Ok(folder)
}

#[cfg(test)]
pub(in crate::handoff) mod tests;
