use super::*;
use serde_json::json;
use std::{collections::HashMap, process::ExitCode};

pub(super) const USAGE: &str = "       sodactl graph pause|resume --url URL [--ca-file ABS]\n       sodactl graph link add FROM TO [--kind trigger|supervise|approval] [OPTIONS] --url URL\n       sodactl graph link set LINE [OPTIONS] --url URL\n       sodactl graph link rm|pause|resume LINE --url URL\nOptions: --on done|blocked --prompt TEXT --output 1..500 | --no-output --when-busy wait|skip --mode notify|delegate --lines 1..500 --limit 1..100. IDs accept unique prefixes of at least four characters. Defaults: trigger done, output 80, wait; approval notify, 40; limit 10. Output is phase/result or phase/code JSON; exit 0/1/2/3. After outcome_unknown inspect graph show and graph history before retrying.";
#[derive(Clone, Copy)]
struct Error(&'static str, &'static str, u8);
const ARG: Error = Error("not_sent", "invalid_arguments", 2);
const OBS: Error = Error("not_sent", "observation_failed", 1);
const UNKNOWN: Error = Error("unobserved", "outcome_unknown", 1);
const OUTPUT: Error = Error("unobserved", "output_failed", 1);

pub(crate) fn matches(args: &[OsString]) -> bool {
    matches!(args, [graph, cmd, ..] if graph == "graph" && (cmd == "link" || cmd == "node" || cmd == "pause" || cmd == "resume"))
}
struct Args {
    action: String,
    targets: Vec<IdSelector>,
    options: HashMap<String, String>,
    url: Url,
    ca: Option<PathBuf>,
}
fn parse(args: &[OsString]) -> Result<Args, Error> {
    let mut i = 0;
    let action = match args.first().and_then(|x| x.to_str()) {
        Some("pause") | Some("resume") => {
            i += 1;
            format!("all_{}", args[0].to_string_lossy())
        }
        Some("link") => {
            i += 2;
            args.get(1).and_then(|x| x.to_str()).ok_or(ARG)?.to_owned()
        }
        _ => return Err(ARG),
    };
    let count = match action.as_str() {
        "add" => 2,
        "set" | "rm" | "pause" | "resume" => 1,
        "all_pause" | "all_resume" => 0,
        _ => return Err(ARG),
    };
    let mut targets = Vec::new();
    for _ in 0..count {
        targets
            .push(IdSelector::parse(args.get(i).and_then(|x| x.to_str()).ok_or(ARG)?).ok_or(ARG)?);
        i += 1;
    }
    let mut options = HashMap::new();
    while i < args.len() {
        let key = args[i].to_str().ok_or(ARG)?;
        if !matches!(
            key,
            "--url"
                | "--ca-file"
                | "--kind"
                | "--on"
                | "--prompt"
                | "--output"
                | "--no-output"
                | "--when-busy"
                | "--mode"
                | "--lines"
                | "--limit"
        ) {
            return Err(ARG);
        }
        i += 1;
        let value = if key == "--no-output" {
            String::new()
        } else {
            let value = args.get(i).and_then(|x| x.to_str()).ok_or(ARG)?.to_owned();
            i += 1;
            value
        };
        if options.insert(key.to_owned(), value).is_some() {
            return Err(ARG);
        }
    }
    let raw = options.remove("--url").unwrap_or_else(client::default_url);
    let ca = options.remove("--ca-file");
    let (url, ca) = client::server(&raw, ca.as_deref().map(Path::new))
        .map_err(|_| Error("not_sent", "invalid_connection", 2))?;
    if action != "add" && options.contains_key("--kind")
        || !matches!(action.as_str(), "add" | "set") && !options.is_empty()
        || options.contains_key("--output") && options.contains_key("--no-output")
    {
        return Err(ARG);
    }
    for (flag, value) in &options {
        match flag.as_str() {
            "--kind" if !matches!(value.as_str(), "trigger" | "supervise" | "approval") => {
                return Err(ARG);
            }
            "--on" if !matches!(value.as_str(), "done" | "blocked") => return Err(ARG),
            "--when-busy" if !matches!(value.as_str(), "wait" | "skip") => return Err(ARG),
            "--mode" if !matches!(value.as_str(), "notify" | "delegate") => return Err(ARG),
            "--output" | "--lines" => {
                number(value, 500)?;
            }
            "--limit" => {
                number(value, 100)?;
            }
            "--prompt" if value.len() > 8 * 1024 => return Err(ARG),
            _ => (),
        }
    }
    Ok(Args {
        action,
        targets,
        options,
        url,
        ca,
    })
}
fn select<'a, T: 'a>(
    items: impl Iterator<Item = (Id, &'a T)>,
    selector: &IdSelector,
) -> Result<&'a T, Error> {
    let mut found = items.filter(|(id, _)| selector.matches(id.0));
    let (_, item) = found
        .next()
        .ok_or(Error("not_sent", "target_not_found", 2))?;
    if found.next().is_some() {
        return Err(Error("not_sent", "target_ambiguous", 2));
    }
    Ok(item)
}
fn pane(projection: &Projection, selector: &IdSelector) -> Result<Id, Error> {
    let panes = projection
        .workspaces
        .iter()
        .flat_map(|w| &w.tabs)
        .flat_map(|t| &t.panes);
    let pane = select(panes.map(|p| (p.pane_id, p)), selector)?;
    if pane.kind != PaneKind::Terminal {
        return Err(Error("not_sent", "target_not_found", 2));
    }
    Ok(pane.pane_id)
}
fn number(raw: &str, max: u16) -> Result<u16, Error> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ARG);
    }
    raw.parse::<u16>()
        .ok()
        .filter(|x| (1..=max).contains(x))
        .ok_or(ARG)
}
fn merge(
    rule: &mut Value,
    limit: &mut u16,
    options: &HashMap<String, String>,
) -> Result<(), Error> {
    let kind = rule["kind"].as_str().ok_or(ARG)?.to_owned();
    for (key, value) in options {
        match key.as_str() {
            "--kind" if value == &kind => (),
            "--limit" => *limit = number(value, 100)?,
            "--on" if kind == "trigger" && matches!(value.as_str(), "done" | "blocked") => {
                rule["on"] = json!(value)
            }
            "--prompt" if kind == "trigger" => rule["prompt"] = json!(value),
            "--output" if kind == "trigger" => rule["output_lines"] = json!(number(value, 500)?),
            "--no-output" if kind == "trigger" => rule["output_lines"] = Value::Null,
            "--when-busy" if kind == "trigger" && matches!(value.as_str(), "wait" | "skip") => {
                rule["when_busy"] = json!(value)
            }
            "--mode" if kind == "approval" && matches!(value.as_str(), "notify" | "delegate") => {
                rule["mode"] = json!(value)
            }
            "--lines" if kind == "approval" => rule["output_lines"] = json!(number(value, 500)?),
            _ => return Err(ARG),
        }
    }
    if !wire::valid_rule(rule.clone()) {
        return Err(ARG);
    }
    Ok(())
}
fn connection(error: Failure) -> Error {
    match error.code {
        3 => Error("rejected", "auth_rejected", 3),
        2 => Error("not_sent", "invalid_connection", 2),
        _ => Error("not_sent", "connection_failed", 1),
    }
}
fn read_error(error: Failure) -> Error {
    if error.code == 3 {
        Error("rejected", "auth_rejected", 3)
    } else {
        OBS
    }
}
fn update_error(error: CallError) -> Error {
    match error {
        CallError::Unsent => Error("not_sent", "request_not_sent", 1),
        CallError::Rejected(code) => match code.as_str() {
            "authentication_required" => Error("rejected", "auth_rejected", 3),
            "revision_conflict" => Error("rejected", "revision_conflict", 1),
            "invalid_request" => Error("rejected", "invalid_request", 1),
            "not_found" => Error("rejected", "not_found", 1),
            "capacity" => Error("rejected", "capacity", 1),
            "observation_limit" => Error("rejected", "observation_limit", 1),
            "frame_overlap" => Error("rejected", "frame_overlap", 1),
            _ => UNKNOWN,
        },
        _ => UNKNOWN,
    }
}
async fn perform(args: Args) -> Result<Value, Error> {
    let server = Server::connect(args.url, args.ca)
        .await
        .map_err(connection)?;
    let request = server
        .request(reqwest::Method::GET, "api/v1/ws")
        .map_err(connection)?;
    let mut socket = Socket::connect(request, &server.origin())
        .await
        .map_err(connection)?;
    let deadline = Instant::now() + READ_TIME;
    let old = settings(&mut socket, deadline).await.map_err(read_error)?;
    let (operation, expected) = match args.action.as_str() {
        "all_pause" | "all_resume" => {
            let paused = args.action == "all_pause";
            (
                json!({"op":"pause_all","paused":paused}),
                json!({"paused":paused}),
            )
        }
        "add" => {
            let projection = projection(&mut socket, deadline)
                .await
                .map_err(read_error)?;
            let from = pane(&projection, &args.targets[0])?;
            let to = pane(&projection, &args.targets[1])?;
            if from == to {
                return Err(ARG);
            }
            let mut rule = match args.options.get("--kind").map(String::as_str) {
                None | Some("trigger") => {
                    json!({"kind":"trigger","on":"done","prompt":"次の結果を確認して、続きの作業をしてください。\n\n{output}","output_lines":80,"when_busy":"wait"})
                }
                Some("supervise") => json!({"kind":"supervise"}),
                Some("approval") => json!({"kind":"approval","mode":"notify","output_lines":40}),
                _ => return Err(ARG),
            };
            let mut limit = 10;
            merge(&mut rule, &mut limit, &args.options)?;
            let exp = json!({"from":from,"to":to,"rule":rule,"limit":limit,"paused":false});
            (
                json!({"op":"add","from":from,"to":to,"rule":rule,"limit":limit}),
                exp,
            )
        }
        action => {
            let link = select(old.links.iter().map(|l| (l.id, l)), &args.targets[0])?;
            let old_link = serde_json::to_value(link).map_err(|_| OBS)?;
            match action {
                "set" => {
                    let mut rule = old_link["rule"].clone();
                    let mut limit = link.limit;
                    merge(&mut rule, &mut limit, &args.options)?;
                    (
                        json!({"op":"edit","id":link.id,"rule":rule,"limit":limit}),
                        json!({"id":link.id,"from":link.from,"to":link.to,"rule":rule,"limit":limit,"user_paused":link.user_paused}),
                    )
                }
                "rm" => (json!({"op":"remove","id":link.id}), json!({"id":link.id})),
                "pause" | "resume" => {
                    let paused = action == "pause";
                    let expected = json!({"id":link.id,"from":link.from,"to":link.to,
                        "rule":old_link["rule"],"limit":link.limit,"user_paused":paused});
                    (
                        json!({"op":"pause_link","id":link.id,"paused":paused}),
                        expected,
                    )
                }
                _ => return Err(ARG),
            }
        }
    };
    let reply = socket
        .call_with_start(
            Method::GraphLinksUpdate,
            json!({"base_revision":old.revision,"operations":[operation]}),
            deadline,
            deadline,
        )
        .await
        .map_err(update_error)?;
    let reply = reply.ok_or(Error("not_sent", "request_not_sent", 1))?;
    let new = Settings::decode(reply).ok_or(UNKNOWN)?;
    if old.revision.checked_add(1) != Some(new.revision) {
        return Err(UNKNOWN);
    }
    let result = serde_json::to_value(&new).map_err(|_| UNKNOWN)?;
    let matches_fields = |v: &Value| {
        expected
            .as_object()
            .is_some_and(|e| e.iter().all(|(k, value)| v.get(k) == Some(value)))
    };
    let valid = match args.action.as_str() {
        "all_pause" | "all_resume" => matches_fields(&result),
        "add" => {
            let old_ids: HashSet<_> = old.links.iter().map(|l| l.id).collect();
            let added: Vec<_> = new
                .links
                .iter()
                .filter(|l| !old_ids.contains(&l.id))
                .collect();
            added.len() == 1 && serde_json::to_value(added[0]).is_ok_and(|v| matches_fields(&v))
        }
        "rm" => !result["links"]
            .as_array()
            .ok_or(UNKNOWN)?
            .iter()
            .any(matches_fields),
        _ => result["links"]
            .as_array()
            .ok_or(UNKNOWN)?
            .iter()
            .any(matches_fields),
    };
    if !valid {
        return Err(UNKNOWN);
    }
    Ok(result)
}
fn output(value: Value) -> Result<(), Error> {
    let raw =
        serde_json::to_string(&json!({"phase":"observed","result":value})).map_err(|_| OUTPUT)?;
    let mut line = String::new();
    for c in raw.chars() {
        if matches!(c, '\u{007f}'..='\u{009f}' | '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
            use std::fmt::Write as _;
            write!(line, "\\u{:04x}", c as u32).map_err(|_| OUTPUT)?;
        } else {
            line.push(c);
        }
        if line.len() >= 6 * (sodashitsu_domain::MAX_DOCUMENT_BYTES + 8192 + 256) {
            return Err(OUTPUT);
        }
    }
    line.push('\n');
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(line.as_bytes())
        .and_then(|_| stdout.flush())
        .map_err(|_| OUTPUT)
}
pub(crate) fn run(args: &[OsString]) -> ExitCode {
    if args.first().and_then(|s| s.to_str()) == Some("node") {
        return run_node(&args[1..]);
    }
    let result = parse(args).and_then(|args| {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| Error("not_sent", "connection_failed", 1))?;
        runtime.block_on(perform(args)).and_then(output)
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Error(phase, code, exit)) => {
            let _ = writeln!(
                io::stderr().lock(),
                "{}",
                json!({"phase":phase,"code":code})
            );
            ExitCode::from(exit)
        }
    }
}

fn run_node(args: &[OsString]) -> ExitCode {
    let sub = args.first().and_then(|s| s.to_str()).unwrap_or("");
    if !matches!(sub, "add" | "rm" | "rekey") {
        eprintln!("Usage: sodactl graph node add|rm|rekey TARGET [--key KEY] [--url URL] [--ca-file ABS]");
        return ExitCode::from(2);
    }
    let Some(target) = args.get(1).and_then(|s| s.to_str()) else {
        eprintln!("Usage: sodactl graph node add|rm|rekey TARGET [--key KEY] [--url URL] [--ca-file ABS]");
        return ExitCode::from(2);
    };
    let mut key: Option<String> = None;
    let mut raw_url = client::default_url();
    let mut ca: Option<PathBuf> = None;
    let mut i = 2usize;
    while i < args.len() {
        match args[i].to_str() {
            Some("--key") => {
                let Some(v) = args.get(i + 1).and_then(|s| s.to_str()) else {
                    return ExitCode::from(2);
                };
                key = Some(v.to_owned());
                i += 2;
            }
            Some("--url") => {
                let Some(v) = args.get(i + 1).and_then(|s| s.to_str()) else {
                    return ExitCode::from(2);
                };
                raw_url = v.to_owned();
                i += 2;
            }
            Some("--ca-file") => {
                let Some(v) = args.get(i + 1) else {
                    return ExitCode::from(2);
                };
                ca = Some(PathBuf::from(v));
                i += 2;
            }
            _ => return ExitCode::from(2),
        }
    }
    let Ok((base, ca)) = client::server(&raw_url, ca.as_deref()) else {
        return ExitCode::from(2);
    };
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(_) => return ExitCode::from(1),
    };
    let res: Result<Value, Error> = runtime.block_on(async {
        let session = match client::secret_for_url("SODA_SESSION", Some(base.as_str())) {
            Ok(s) => s,
            Err(_) => {
                if let Ok(token) = client::secret("SODA_TOKEN") {
                    client::login_and_cache(&base, ca.clone(), &token)
                        .await
                        .map_err(|_| Error("not_sent", "authentication_required", 3))?
                } else {
                    return Err(Error("not_sent", "authentication_required", 3));
                }
            }
        };
        let http = client::http(ca.clone())
            .await
            .map_err(|_| Error("not_sent", "connection_failed", 1))?;
        let endpoint = base
            .join("api/v1/graph/nodes")
            .map_err(|_| Error("not_sent", "connection_failed", 1))?;
        let body = json!({
            "action": sub,
            "target": target,
            "key": key,
        });
        let resp = http
            .post(endpoint.clone())
            .header(reqwest::header::COOKIE, format!("soda_rust_session={session}"))
            .json(&body)
            .send()
            .await
            .map_err(|_| UNKNOWN)?;
        let resp = if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            if let Some(store) = client::SessionStore::default_store() {
                store.clear(base.as_str());
            }
            if let Ok(token) = client::secret("SODA_TOKEN") {
                let fresh = client::login_and_cache(&base, ca, &token)
                    .await
                    .map_err(|_| Error("not_sent", "authentication_required", 3))?;
                http.post(endpoint)
                    .header(reqwest::header::COOKIE, format!("soda_rust_session={fresh}"))
                    .json(&body)
                    .send()
                    .await
                    .map_err(|_| UNKNOWN)?
            } else {
                return Err(Error("not_sent", "authentication_required", 3));
            }
        } else {
            resp
        };
        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(Error("not_sent", "authentication_required", 3));
        }
        if resp.status() == reqwest::StatusCode::BAD_REQUEST {
            return Err(ARG);
        }
        let bytes = client::bounded_body(resp, 1024 * 1024)
            .await
            .map_err(|_| UNKNOWN)?;
        serde_json::from_slice(&bytes).map_err(|_| UNKNOWN)
    });
    match res.and_then(output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let _ = writeln!(io::stdout().lock(), "{}", json!({"phase":err.0,"code":err.1}));
            ExitCode::from(err.2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_preserves_unspecified_fields_and_rejects_wrong_kind() {
        let mut rule = json!({"kind":"trigger","on":"blocked","prompt":"custom", "output_lines":30,"when_busy":"skip"});
        let mut limit = 7;
        let options = HashMap::from([("--output".to_owned(), "12".to_owned())]);
        assert!(merge(&mut rule, &mut limit, &options).is_ok());
        assert_eq!(
            rule,
            json!({"kind":"trigger","on":"blocked","prompt":"custom", "output_lines":12,"when_busy":"skip"})
        );
        assert_eq!(limit, 7);
        assert!(
            merge(
                &mut rule,
                &mut limit,
                &HashMap::from([("--mode".into(), "notify".into())])
            )
            .is_err()
        );
    }

    #[test]
    fn parse_rejects_duplicate_and_conflicting_options() {
        let args = |values: &[&str]| values.iter().map(OsString::from).collect::<Vec<_>>();
        assert!(
            parse(&args(&[
                "link",
                "add",
                "1234",
                "5678",
                "--url",
                "http://127.0.0.1:1",
                "--output",
                "3",
                "--no-output"
            ]))
            .is_err()
        );
        assert!(
            parse(&args(&[
                "link",
                "set",
                "1234",
                "--url",
                "http://127.0.0.1:1",
                "--kind",
                "trigger"
            ]))
            .is_err()
        );
    }
}
