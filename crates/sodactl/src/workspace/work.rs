use crate::{client, machines::Server};
use reqwest::{Method, StatusCode, header};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    pane_invocation::parse_id, work_binding as binding, work_memory as memory,
};
use std::{
    ffi::OsString,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

struct Error {
    phase: &'static str,
    code: String,
    exit: u8,
    known: Value,
}
impl Error {
    fn new(phase: &'static str, code: &str, exit: u8, known: &Value) -> Self {
        Self {
            phase,
            code: code.into(),
            exit,
            known: known.clone(),
        }
    }
    fn output(self) -> ExitCode {
        let _ = writeln!(
            io::stderr().lock(),
            "{}",
            json!({"phase":self.phase,"code":self.code,"known":self.known})
        );
        ExitCode::from(self.exit)
    }
}
struct Args {
    url: reqwest::Url,
    ca: Option<PathBuf>,
    body: Value,
    known: Value,
    memory: bool,
    mutation: bool,
    phase: &'static str,
}
fn invalid(known: &Value) -> Error {
    Error::new("before_send", "invalid_input", 2, known)
}
fn parse(args: &[OsString], stdin: &mut impl Read) -> Result<Args, Error> {
    let mut known = json!({});
    let bad = || crate::Failure::input("invalid work command");
    let first = args
        .first()
        .and_then(|v| v.to_str())
        .ok_or_else(|| invalid(&known))?;
    let kind = args
        .get(1)
        .and_then(|v| v.to_str())
        .ok_or_else(|| invalid(&known))?;
    let mut n = 2;
    let sub = if first == "binding" && kind == "prepare" {
        n += 1;
        Some(
            args.get(2)
                .and_then(|v| v.to_str())
                .ok_or_else(|| invalid(&known))?,
        )
    } else {
        None
    };
    let name = if first == "memory" && matches!(kind, "read" | "write") {
        n += 1;
        let name = args
            .get(2)
            .and_then(|v| v.to_str())
            .ok_or_else(|| invalid(&known))?;
        memory::Name::new(name.to_owned()).map_err(|_| invalid(&known))?;
        known["name"] = json!(name);
        Some(name)
    } else {
        None
    };
    let mut options = client::option_pairs(&args[n..], bad).map_err(|_| invalid(&known))?;
    let mut take = |key: &str| -> Result<String, Error> {
        options
            .remove(key)
            .and_then(|v| v.to_str())
            .map(str::to_owned)
            .ok_or_else(|| invalid(&known))
    };
    let url = take("--url").unwrap_or_else(|_| client::default_url());
    let workspace = take("--workspace")?;
    let pane = take("--pane")?;
    let run = take("--run")?;
    for id in [&workspace, &pane, &run] {
        if parse_id(id).is_none() {
            return Err(invalid(&known));
        }
    }
    known["workspace_id"] = json!(workspace);
    known["pane_id"] = json!(pane);
    known["run_id"] = json!(run);
    let mut body =
        json!({"workspace_id":workspace,"pane_id":pane,"run_id":run,"connection_id":null});
    // All option values are read from the same map; duplicates were rejected above.
    macro_rules! get {
        ($key:expr) => {
            options
                .remove($key)
                .and_then(|v| v.to_str())
                .map(str::to_owned)
                .ok_or_else(|| invalid(&known))?
        };
    }
    let (is_memory, mutation, phase) = match (first, kind, sub) {
        ("binding", "status", None) => {
            body["action"] = json!("read");
            (false, false, "observed")
        }
        ("binding", "prepare", Some(intent @ ("set" | "clear")))
        | ("binding", intent @ ("set" | "clear"), None) => {
            let prepare = kind == "prepare";
            let rev = get!("--expect-revision");
            if !(intent == "set" && rev == "none") && parse_id(&rev).is_none() {
                return Err(invalid(&known));
            }
            known["expected_revision"] = if rev == "none" {
                Value::Null
            } else {
                json!(rev)
            };
            body["expected_revision"] = known["expected_revision"].clone();
            if intent == "set" {
                let target = get!("--target-workspace");
                if parse_id(&target).is_none() {
                    return Err(invalid(&known));
                }
                known["target_workspace_id"] = json!(target);
                body["target_workspace_id"] = json!(target);
            }
            if prepare {
                body["action"] = json!("prepare");
                body["intent"] = json!(intent);
            } else {
                let confirm = get!("--confirm");
                if parse_id(&confirm).is_none() {
                    return Err(invalid(&known));
                }
                known["context_id"] = json!(confirm);
                body["context_id"] = json!(confirm);
                body["action"] = json!(intent);
            }
            (
                false,
                !prepare,
                if prepare { "prepared" } else { "committed" },
            )
        }
        ("memory", "context", None) => {
            let rev = get!("--binding-revision");
            if parse_id(&rev).is_none() {
                return Err(invalid(&known));
            }
            known["binding_revision"] = json!(rev);
            body["expected_revision"] = json!(rev);
            body["action"] = json!("prepare");
            body["intent"] = json!("memory");
            (false, false, "prepared")
        }
        ("memory", action @ ("list" | "read" | "write"), None) => {
            let rev = get!("--binding-revision");
            if parse_id(&rev).is_none() {
                return Err(invalid(&known));
            }
            known["binding_revision"] = json!(rev);
            body["binding_revision"] = json!(rev);
            let context = get!("--context");
            if parse_id(&context).is_none() {
                return Err(invalid(&known));
            }
            known["context_id"] = json!(context);
            body["context_id"] = json!(context);
            body["action"] = json!(action);
            if let Some(name) = name {
                body["name"] = json!(name);
            }
            if action == "write" {
                let version = get!("--expect-version");
                if version != "new" && memory::ContentVersion::new(version.clone()).is_err() {
                    return Err(invalid(&known));
                }
                known["expected_version"] = if version == "new" {
                    Value::Null
                } else {
                    json!(version)
                };
                body["expected_version"] = known["expected_version"].clone();
            }
            (
                true,
                action == "write",
                if action == "write" {
                    "committed"
                } else {
                    "observed"
                },
            )
        }
        _ => return Err(invalid(&known)),
    };
    let ca = options.remove("--ca-file").map(Path::new);
    if !options.is_empty() {
        return Err(invalid(&known));
    }
    let (url, ca) = client::server(&url, ca).map_err(|_| invalid(&known))?;
    if is_memory && mutation {
        let mut bytes = Vec::new();
        stdin
            .take((memory::TEXT_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| Error::new("before_send", "input_io", 1, &known))?;
        let text = String::from_utf8(bytes).map_err(|_| invalid(&known))?;
        memory::Text::new(text.clone()).map_err(|_| invalid(&known))?;
        known["submitted_sha256"] =
            json!(sodashitsu_workspace_files::Version::of(text.as_bytes()).as_str());
        body["text"] = json!(text);
    }
    Ok(Args {
        url,
        ca,
        body,
        known,
        memory: is_memory,
        mutation,
        phase,
    })
}

async fn execute(args: Args) -> Result<Value, Error> {
    let known = &args.known;
    let server = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        Server::connect(args.url.clone(), args.ca.clone()),
    )
    .await
    .map_err(|_| Error::new("before_send", "connection_failed", 1, known))?
    .map_err(|e| {
        Error::new(
            "before_send",
            if e.code == 2 {
                "invalid_input"
            } else {
                "connection_failed"
            },
            e.code,
            known,
        )
    })?;
    execute_with_server(args, &server).await
}

async fn execute_with_server(args: Args, server: &Server) -> Result<Value, Error> {
    let known = &args.known;
    let route = if args.memory {
        "api/v1/work/memory"
    } else {
        "api/v1/work/binding"
    };
    let unavailable = || {
        Error::new(
            if args.mutation {
                "unknown"
            } else {
                "unavailable"
            },
            "response_unavailable",
            1,
            known,
        )
    };
    let request = server
        .request(Method::POST, route)
        .map_err(|_| Error::new("before_send", "connection_failed", 1, known))?
        .header(header::ORIGIN, server.origin())
        .json(&args.body);
    let response = tokio::time::timeout(std::time::Duration::from_secs(15), request.send())
        .await
        .map_err(|_| unavailable())?
        .map_err(|e| {
            if e.is_connect() {
                Error::new("before_send", "connection_failed", 1, known)
            } else {
                unavailable()
            }
        })?;
    let status = response.status();
    if !client::json_response(&response) {
        return Err(unavailable());
    }
    let limit = if status != StatusCode::OK {
        4096
    } else if args.memory {
        memory::HTTP_BYTES
    } else {
        64 * 1024
    };
    let bytes = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        client::response_bytes(response, limit),
    )
    .await
    .map_err(|_| unavailable())?
    .map_err(|_| unavailable())?;
    if status != StatusCode::OK {
        let value = sodashitsu_protocol::json::parse(
            &bytes,
            sodashitsu_protocol::json::Limits {
                input_bytes: 4096,
                output_bytes: 4096,
                max_depth: 4,
                max_nodes: 16,
            },
        )
        .ok();
        let code = value
            .as_ref()
            .and_then(Value::as_object)
            .filter(|v| v.len() == 1)
            .and_then(|v| v.get("error"))
            .and_then(Value::as_object)
            .filter(|v| v.len() == 1)
            .and_then(|v| v.get("code"))
            .and_then(Value::as_str);
        let auth = (status == StatusCode::UNAUTHORIZED && code == Some("authentication_required"))
            || (status == StatusCode::FORBIDDEN && code == Some("origin_or_host_rejected"));
        let rejected = matches!(
            (status.as_u16(), code),
            (400, Some("work_invalid"))
                | (404, Some("work_not_found"))
                | (
                    409,
                    Some("work_stale" | "work_changed" | "work_unsupported")
                )
                | (429, Some("work_busy"))
                | (413, Some("work_memory_limit"))
                | (403, Some("origin_or_host_rejected"))
        );
        return Err(Error::new(
            if rejected || (auth && !args.mutation) {
                "rejected"
            } else if args.mutation {
                "unknown"
            } else {
                "unavailable"
            },
            code.filter(|_| rejected || auth)
                .unwrap_or("response_unavailable"),
            if auth { 3 } else { 1 },
            known,
        ));
    }
    let request_bytes = serde_json::to_vec(&args.body).map_err(|_| unavailable())?;
    let result = if args.memory {
        let request = memory::NormalRequest::parse(&request_bytes).map_err(|_| unavailable())?;
        memory::Reply::parse_normal(&bytes, &request).map_err(|_| unavailable())?;
        serde_json::from_slice(&bytes).map_err(|_| unavailable())?
    } else {
        let request = binding::NormalRequest::parse(&request_bytes).ok_or_else(unavailable)?;
        binding::parse_normal_reply(&bytes, &request).ok_or_else(unavailable)?
    };
    Ok(json!({"phase":args.phase,"result":result}))
}
pub(super) fn run(args: &[OsString]) -> ExitCode {
    let result = (|| {
        let args = parse(args, &mut io::stdin().lock())?;
        let known = args.known.clone();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| Error::new("before_send", "connection_failed", 1, &known))?;
        let value = rt.block_on(execute(args))?;
        writeln!(io::stdout().lock(), "{value}")
            .map_err(|_| Error::new("unavailable", "output_io", 1, &known))?;
        Ok(())
    })();
    result.map_or_else(Error::output, |()| ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "83f0dd94-8ec0-4f2e-a84c-bfd1d49f8ee0";
    fn input(parts: &[&str], bytes: &[u8]) -> Result<Args, Error> {
        let mut a: Vec<OsString> = parts.iter().map(OsString::from).collect();
        a.extend(
            [
                "--url",
                "http://127.0.0.1:1/",
                "--workspace",
                ID,
                "--pane",
                ID,
                "--run",
                ID,
            ]
            .into_iter()
            .map(OsString::from),
        );
        parse(&a, &mut &*bytes)
    }
    #[test]
    fn input_requires_complete_canonical_ids_unique_options_and_bounded_utf8() {
        assert!(input(&["binding", "status"], b"").is_ok());
        for parts in [
            vec!["binding", "status", "--pane", ID],
            vec![
                "binding",
                "clear",
                "--confirm",
                ID,
                "--expect-revision",
                "none",
            ],
            vec![
                "memory",
                "read",
                "../x",
                "--context",
                ID,
                "--binding-revision",
                ID,
            ],
            vec![
                "binding",
                "set",
                "--expect-revision",
                "none",
                "--target-workspace",
                "00000000-0000-0000-0000-000000000000",
                "--confirm",
                ID,
            ],
        ] {
            assert!(input(&parts, b"").is_err());
        }
        let write = [
            "memory",
            "write",
            "note",
            "--context",
            ID,
            "--binding-revision",
            ID,
            "--expect-version",
            "new",
        ];
        assert!(input(&write, &vec![b'a'; memory::TEXT_BYTES + 1]).is_err());
        assert!(input(&write, &[0xff]).is_err());
        let args = input(&write, "日本語\r\n\t".as_bytes()).ok().unwrap();
        assert_eq!(args.body["text"], "日本語\r\n\t");
        assert_eq!(args.body["connection_id"], Value::Null);
        assert!(
            input(
                &[
                    "memory",
                    "write",
                    "note",
                    "--context",
                    ID,
                    "--binding-revision",
                    ID,
                    "--expect-version",
                    "A"
                ],
                b""
            )
            .is_err()
        );
    }
    #[test]
    fn invalid_write_options_and_url_do_not_read_stdin() {
        struct CountReads(usize);
        impl Read for CountReads {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                self.0 += 1;
                Ok(0)
            }
        }
        for (url, extra) in [
            ("http://127.0.0.1:1/", vec!["--unknown", "x"]),
            ("http://example.com/", vec![]),
        ] {
            let args: Vec<OsString> = [
                "memory",
                "write",
                "note",
                "--context",
                ID,
                "--binding-revision",
                ID,
                "--expect-version",
                "new",
                "--url",
                url,
                "--workspace",
                ID,
                "--pane",
                ID,
                "--run",
                ID,
            ]
            .into_iter()
            .chain(extra)
            .map(OsString::from)
            .collect();
            let mut reader = CountReads(0);
            assert!(parse(&args, &mut reader).is_err());
            assert_eq!(reader.0, 0);
        }
    }
    #[tokio::test]
    async fn mutation_auth_and_mismatched_reply_are_unknown() {
        let write = [
            "memory",
            "write",
            "note",
            "--context",
            ID,
            "--binding-revision",
            ID,
            "--expect-version",
            "new",
        ];
        let server = super::super::tests::http_fixture(
            401,
            r#"{"error":{"code":"authentication_required"}}"#,
            1,
        );
        let err = execute_with_server(input(&write, b"abc").ok().unwrap(), &server)
            .await
            .err()
            .unwrap();
        assert_eq!((err.phase, err.exit), ("unknown", 3));
        assert_eq!(err.known["name"], "note");
        assert_eq!(
            err.known["submitted_sha256"],
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let response = json!({"version":1,"action":"write","workspace_id":ID,"pane_id":ID,"run_id":ID,"connection_id":null,"context_id":ID,"binding_revision":ID,"name":"note","content_version":"0".repeat(64)}).to_string();
        let server = super::super::tests::http_fixture(200, &response, 1);
        let err = execute_with_server(input(&write, b"abc").ok().unwrap(), &server)
            .await
            .err()
            .unwrap();
        assert_eq!(err.phase, "unknown");
        let response = json!({"version":1,"action":"write","workspace_id":ID,"pane_id":ID,"run_id":ID,"connection_id":null,"context_id":"73f0dd94-8ec0-4f2e-a84c-bfd1d49f8ee0","binding_revision":ID,"name":"note","content_version":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}).to_string();
        let server = super::super::tests::http_fixture(200, &response, 1);
        let err = execute_with_server(input(&write, b"abc").ok().unwrap(), &server)
            .await
            .err()
            .unwrap();
        assert_eq!(err.phase, "unknown");
    }
}
