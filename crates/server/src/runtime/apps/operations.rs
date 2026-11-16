//! Only the actual current author run may publish operations or complete a call.
use super::{journal::Effect, *};
use serde_json::{Value, json};
use sodashitsu_apps::Register;
use sodashitsu_extension_host::{controller::ports::BusinessError, request::Request};
pub(super) struct Registration {
    pub version: Id,
    pub definitions: Register,
}
pub(super) fn business(e: Error) -> BusinessError {
    let code = match e {
        Error::Unauthorized => "unauthorized",
        Error::Conflict => "conflict",
        Error::NotFound => "not_found",
        Error::Busy => "busy",
        Error::ObservationLimit => "limit",
        _ => "unavailable",
    };
    BusinessError::new(code, "app operation is unavailable")
}
fn parse(e: sodashitsu_apps::Error) -> BusinessError {
    BusinessError::new(
        if e == sodashitsu_apps::Error::Limit {
            "limit"
        } else {
            "invalid_input"
        },
        "invalid app input",
    )
}
impl Broker {
    pub(in crate::runtime) fn handle_app(
        &self,
        context: &RunContext,
        request: &Request,
    ) -> std::result::Result<Option<Value>, BusinessError> {
        match request.method() {
            "app.register" => {
                let input = Register::from_value(request.params().cloned().ok_or_else(|| {
                    BusinessError::new("invalid_input", "app parameters required")
                })?)
                .map_err(parse)?;
                self.register_operations(context, input)
                    .map(Some)
                    .map_err(business)
            }
            "app.result" => {
                let result = sodashitsu_apps::AuthorResult::from_value(
                    request.params().cloned().ok_or_else(|| {
                        BusinessError::new("invalid_input", "app parameters required")
                    })?,
                )
                .map_err(parse)?;
                self.author_result(context, result)
                    .map(Some)
                    .map_err(business)
            }
            _ => Ok(None),
        }
    }
    fn register_operations(&self, context: &RunContext, definitions: Register) -> Result<Value> {
        let run = Id::parse(context.authority.run_id().as_str()).map_err(|_| Error::Internal)?;
        context
            .authority
            .with_run(|| {
                if self.clients.status() != Status::Running {
                    return Err(Error::Closed);
                }
                let mut state = self.state.lock().map_err(|_| Error::Internal)?;
                let c = state.contexts.get(&run).ok_or(Error::Conflict)?;
                if c.app_declarations().key() != context.app_declarations().key()
                    || c.app_declarations().digest() != context.app_declarations().digest()
                {
                    return Err(Error::Conflict);
                }
                if let Some(old) = state.operations.get(&run)
                    && old.definitions == definitions
                {
                    return Ok(json!({
                        "key":context.app_declarations().key(),
                        "version":old.version,
                        "changed":false
                    }));
                }
                let version = Id::new().map_err(|_| Error::Internal)?;
                self.journal.invalidate(
                    |r| {
                        r.target.as_ref().is_some_and(|t| t.run_id() == run)
                            && r.effect == Effect::None
                    },
                    "registration_changed",
                )?;
                state.operations.insert(
                    run,
                    Registration {
                        version,
                        definitions,
                    },
                );
                Ok(json!({
                    "key":context.app_declarations().key(),
                    "version":version,
                    "changed":true
                }))
            })
            .map_err(|_| Error::Conflict)?
    }
}
