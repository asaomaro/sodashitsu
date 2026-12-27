//! Private installer entry point: preserve the user's status line and report quotas.
use std::{ffi::OsString, process::ExitCode};

pub(super) fn run(args: &[OsString]) -> ExitCode {
    #[cfg(unix)]
    {
        return linux::run(args);
    }
    #[cfg(windows)]
    {
        return windows::run(args);
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = args;
        ExitCode::SUCCESS
    }
}

#[cfg(windows)]
mod windows {
    use sodashitsu_protocol::statusline_wrap::{self, Original};
    use std::{
        ffi::OsString,
        io::{Read, Write},
        path::PathBuf,
        process::{Command, ExitCode, Stdio},
    };

    const REPORT_MAX: usize = 1024 * 1024;

    fn options(args: &[OsString]) -> Option<(String, PathBuf)> {
        let [a, original, b, state] = args else {
            return None;
        };
        if a != "--original" || b != "--state" {
            return None;
        }
        let original = original.to_str()?.to_owned();
        let state = PathBuf::from(state);
        state.file_name().is_some().then_some((original, state))
    }

    fn resolve_original(encoded: &str, state_path: &PathBuf) -> Option<String> {
        let original = statusline_wrap::decode_original(encoded).ok()?;
        if matches!(original, Original::Inline { .. }) {
            return statusline_wrap::original_command(&original).ok().flatten();
        }
        let bytes = std::fs::read(state_path).ok()?;
        if bytes.len() > statusline_wrap::MAX_SIDECAR_BYTES {
            return None;
        }
        statusline_wrap::decode_sidecar(&bytes)
            .ok()?
            .original_command
    }

    pub(super) fn run(args: &[OsString]) -> ExitCode {
        let Some((encoded, state)) = options(args) else {
            return ExitCode::SUCCESS;
        };
        let mut input = Vec::new();
        let _ = std::io::stdin()
            .take(REPORT_MAX as u64)
            .read_to_end(&mut input);
        let Some(cmd) = resolve_original(&encoded, &state) else {
            return ExitCode::SUCCESS;
        };
        if cmd.trim().is_empty() {
            return ExitCode::SUCCESS;
        }
        let Ok(mut child) = Command::new("cmd")
            .args(["/C", &cmd])
            .stdin(Stdio::piped())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .spawn()
        else {
            return ExitCode::SUCCESS;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&input);
        }
        match child.wait() {
            Ok(status) => status
                .code()
                .map(|c| ExitCode::from(c.clamp(0, 255) as u8))
                .unwrap_or(ExitCode::SUCCESS),
            Err(_) => ExitCode::SUCCESS,
        }
    }
}

#[cfg(unix)]
mod linux {
    use nix::{
        fcntl::{FcntlArg, OFlag, fcntl},
        poll::{PollFd, PollFlags, PollTimeout, poll},
        unistd::read,
    };
    use sha2::{Digest, Sha256};
    use sodashitsu_persist::{
        file::{BoundedFile, ParentDir, ReadPolicy},
        operation::{OperationPool, Outcome},
    };
    use sodashitsu_protocol::{
        agent_usage_report::{Report, Spend, Window},
        json::{Limits, parse},
        pane_invocation::Operation,
        statusline_wrap::{self, Original},
    };
    use std::os::{
        fd::AsFd,
        unix::process::{CommandExt, ExitStatusExt},
    };
    use std::{
        env,
        ffi::OsString,
        fs::File,
        io::{Read, Seek, Write},
        path::{Component, Path, PathBuf},
        process::{Command, ExitCode, Stdio},
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::{Duration, Instant},
    };
    use tokio::{
        signal::unix::{Signal, SignalKind, signal},
        sync::oneshot,
    };

    const REPORT_MAX: usize = 1024 * 1024;
    const INPUT_TIME: Duration = Duration::from_secs(3);
    const REPORT_TIME: Duration = Duration::from_millis(200);

    fn options(args: &[OsString]) -> Option<(String, PathBuf)> {
        let [a, original, b, state] = args else {
            return None;
        };
        if a != "--original" || b != "--state" {
            return None;
        }
        let original = original.to_str()?.to_owned();
        let state = PathBuf::from(state);
        (state.is_absolute() && state.file_name().is_some()).then_some((original, state))
    }

    async fn settled<T>(outcome: Outcome<T>) -> Option<T> {
        match outcome {
            Outcome::Finished(result) => result.ok(),
            Outcome::TimedOut(cancel) | Outcome::Cancelled(cancel) => {
                cancel.settled().await;
                None
            }
            Outcome::CommitInProgress(pending) => {
                let _ = pending.wait().await;
                None
            }
        }
    }
    async fn resolve_original(
        pool: &OperationPool,
        encoded: &str,
        path: &Path,
    ) -> Option<Option<String>> {
        let original = statusline_wrap::decode_original(encoded).ok()?;
        if matches!(original, Original::Inline { .. }) {
            return statusline_wrap::original_command(&original).ok();
        }
        let path = path.to_owned();
        let op = pool
            .start(Duration::from_secs(2), move |context| {
                let file = BoundedFile::open(
                    context,
                    &path,
                    ReadPolicy::private(statusline_wrap::MAX_SIDECAR_BYTES)?,
                )?;
                file.read_stable(context)
            })
            .ok()?;
        let bytes = settled(op.wait().await).await?;
        Some(
            statusline_wrap::decode_sidecar(&bytes)
                .ok()?
                .original_command,
        )
    }

    fn normalized_config() -> Option<PathBuf> {
        let path = env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".claude")))?;
        normalized_path(path)
    }
    fn normalized_path(path: PathBuf) -> Option<PathBuf> {
        let path = if path.is_absolute() {
            path
        } else {
            env::current_dir().ok()?.join(path)
        };
        let mut result = PathBuf::new();
        for component in path.components() {
            match component {
                Component::RootDir => result.push("/"),
                Component::CurDir => (),
                Component::ParentDir => {
                    result.pop();
                }
                Component::Normal(c) => result.push(c),
                Component::Prefix(_) => return None,
            }
        }
        Some(result)
    }
    fn safe_name(value: &str) -> bool {
        !value.is_empty()
            && value != "."
            && value != ".."
            && value.len() <= 64
            && !value
                .chars()
                .any(|c| c.is_control() || c == '/' || c == '\\')
    }
    fn num(value: Option<&serde_json::Value>, max: f64) -> Option<f64> {
        value?
            .as_f64()
            .filter(|x| x.is_finite() && *x >= 0.0 && *x <= max)
    }
    fn reset(value: Option<&serde_json::Value>) -> Option<u64> {
        let sec = num(value, 100_000_000_000.0)?;
        let ms = (sec * 1000.0).round();
        (ms.is_finite() && (0.0..=100_000_000_000_000.0).contains(&ms)).then_some(ms as u64)
    }
    fn window(value: Option<&serde_json::Value>) -> Option<Window> {
        let obj = value?.as_object()?;
        Some(Window {
            used_percent: num(obj.get("used_percentage"), 100_000.0)?,
            resets_at_ms: reset(obj.get("resets_at")),
        })
    }
    fn spend(value: Option<&serde_json::Value>) -> Option<Spend> {
        let obj = value?.as_object()?;
        Some(Spend {
            used_percent: num(obj.get("used_percentage"), 100_000.0)?,
            resets_at_ms: reset(obj.get("resets_at")),
            used_usd: num(obj.get("used_usd"), 1_000_000_000.0),
            limit_usd: num(obj.get("limit_usd"), 1_000_000_000.0),
        })
    }
    fn report(bytes: &[u8]) -> Option<Report> {
        let value = parse(
            bytes,
            Limits {
                input_bytes: REPORT_MAX,
                output_bytes: REPORT_MAX,
                max_depth: 32,
                max_nodes: 20_000,
            },
        )
        .ok()?;
        let obj = value.as_object()?;
        let session_id =
            sodashitsu_protocol::pane_invocation::parse_id(obj.get("session_id")?.as_str()?)?;
        let config = normalized_config()?;
        let text = config.to_str()?;
        let hash = Sha256::digest(text.as_bytes());
        let config_key: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
        let default = env::var_os("HOME")
            .and_then(|home| normalized_path(PathBuf::from(home).join(".claude")));
        let config_name = (default.as_ref() != Some(&config))
            .then(|| {
                config
                    .file_name()?
                    .to_str()
                    .filter(|s| safe_name(s))
                    .map(str::to_owned)
            })
            .flatten();
        let limits = obj.get("rate_limits").and_then(|v| v.as_object());
        Some(Report {
            session_id,
            config_key,
            config_name,
            cost_usd: cost(obj.get("cost")),
            five_hour: window(limits.and_then(|l| l.get("five_hour"))),
            seven_day: window(limits.and_then(|l| l.get("seven_day"))),
            spend_limit: spend(limits.and_then(|l| l.get("spend_limit"))),
        })
    }
    fn cost(value: Option<&serde_json::Value>) -> Option<f64> {
        value
            .and_then(|v| v.get("total_cost_usd"))
            .and_then(serde_json::Value::as_f64)
            .filter(|v| v.is_finite() && (0.0..=1_000_000_000.0).contains(v))
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        use serde_json::json;
        #[test]
        fn quota_values_preserve_missing_and_zero() {
            assert_eq!(cost(Some(&json!({"total_cost_usd":0}))), Some(0.0));
            assert_eq!(cost(None), None);
            assert_eq!(cost(Some(&json!({"total_cost_usd":-1}))), None);
            let value = json!({"used_percentage":0,"resets_at":2});
            let got = window(Some(&value)).unwrap();
            assert_eq!(got.used_percent, 0.0);
            assert_eq!(got.resets_at_ms, Some(2000));
            assert!(window(Some(&json!({"resets_at":2}))).is_none());
            assert!(window(Some(&json!({"used_percentage":100001}))).is_none());
            let got = spend(Some(&json!({"used_percentage":2,"used_usd":0}))).unwrap();
            assert_eq!(got.used_usd, Some(0.0));
            assert_eq!(got.limit_usd, None);
            assert!(spend(Some(&json!({"used_usd":5}))).is_none());
        }
        #[test]
        fn internal_arguments_are_exact() {
            assert!(
                options(&[
                    "--original".into(),
                    "x".into(),
                    "--state".into(),
                    "/tmp/s".into()
                ])
                .is_some()
            );
            assert!(
                options(&[
                    "--original".into(),
                    "x".into(),
                    "--state".into(),
                    "relative".into()
                ])
                .is_none()
            );
        }
        #[test]
        fn unicode_control_name_is_not_reported() {
            assert!(!safe_name("config\u{85}name"));
            assert!(safe_name("config-name"));
        }
    }

    fn send_report(report: Report) {
        #[cfg(target_os = "linux")]
        {
            let Some((address, mut request)) = crate::pane_invocation::linux::scope() else {
                return;
            };
            request.operation = Operation::AgentUsageReport(report);
            let _ = crate::pane_invocation::linux::call(
                &address,
                &request,
                Instant::now() + REPORT_TIME,
            );
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = report;
        }
    }
    enum Data {
        Memory(Vec<u8>),
        File(File),
    }
    struct Collected {
        data: Option<Data>,
        report: Option<Vec<u8>>,
    }
    async fn collect(
        pool: &OperationPool,
        state: &Path,
        original: bool,
        cancelled: Arc<AtomicBool>,
    ) -> Option<Collected> {
        // One reader owns the duplicated stdin; polling bounds cancellation latency.
        let parent = state.parent()?.to_owned();
        let pool = pool.clone();
        let runtime = tokio::runtime::Handle::current();
        let (send, receive) = oneshot::channel();
        std::thread::spawn(move || {
            let result = collect_worker(&pool, &runtime, &parent, original, &cancelled);
            let _ = send.send(result);
        });
        receive.await.ok().flatten()
    }
    fn collect_worker(
        pool: &OperationPool,
        runtime: &tokio::runtime::Handle,
        parent: &Path,
        original: bool,
        cancelled: &AtomicBool,
    ) -> Option<Collected> {
        let input = std::io::stdin().as_fd().try_clone_to_owned().ok()?;
        let deadline = Instant::now() + INPUT_TIME;
        let mut bytes = Vec::new();
        let mut spool: Option<File> = None;
        let mut overflow = false;
        let mut chunk = [0_u8; 8192];
        loop {
            if cancelled.load(Ordering::Acquire) || Instant::now() >= deadline {
                return None;
            }
            let mut fds = [PollFd::new(input.as_fd(), PollFlags::POLLIN)];
            match poll(
                &mut fds,
                PollTimeout::try_from(Duration::from_millis(50)).ok()?,
            ) {
                Ok(0) | Err(nix::errno::Errno::EINTR) => continue,
                Err(_) => return None,
                Ok(_) => (),
            }
            let count = match read(&input, &mut chunk) {
                Ok(n) => n,
                Err(nix::errno::Errno::EAGAIN | nix::errno::Errno::EINTR) => continue,
                Err(_) => return None,
            };
            if count == 0 {
                break;
            }
            if !overflow && bytes.len().saturating_add(count) <= REPORT_MAX {
                bytes.extend_from_slice(&chunk[..count]);
                continue;
            }
            if !overflow {
                overflow = true;
                if original {
                    let directory = parent.to_owned();
                    let _entered = runtime.enter();
                    let remaining = deadline.checked_duration_since(Instant::now())?;
                    let operation = pool
                        .start(remaining, move |ctx| {
                            ParentDir::open(ctx, &directory)?.anonymous_file(ctx)
                        })
                        .ok()?;
                    let mut file =
                        runtime.block_on(async { settled(operation.wait().await).await })?;
                    file.write_all(&bytes).ok()?;
                    spool = Some(file);
                }
                bytes.clear();
            }
            if let Some(file) = spool.as_mut() {
                file.write_all(&chunk[..count]).ok()?;
            }
        }
        if overflow {
            Some(Collected {
                data: spool.map(Data::File),
                report: None,
            })
        } else {
            let report = Some(bytes.clone());
            Some(Collected {
                data: original.then_some(Data::Memory(bytes)),
                report,
            })
        }
    }
    async fn next_signal(term: &mut Signal, interrupt: &mut Signal, hangup: &mut Signal) -> i32 {
        tokio::select! { _ = term.recv() => nix::libc::SIGTERM, _ = interrupt.recv() => nix::libc::SIGINT, _ = hangup.recv() => nix::libc::SIGHUP }
    }
    fn pump(mut sink: std::process::ChildStdin, data: Data, cancelled: &AtomicBool) {
        let Ok(flags) = fcntl(&sink, FcntlArg::F_GETFL) else {
            return;
        };
        let flags = OFlag::from_bits_truncate(flags);
        if fcntl(&sink, FcntlArg::F_SETFL(flags | OFlag::O_NONBLOCK)).is_err() {
            return;
        }
        let mut source: Box<dyn Read> = match data {
            Data::Memory(bytes) => Box::new(std::io::Cursor::new(bytes)),
            Data::File(mut file) => {
                if file.rewind().is_err() {
                    return;
                }
                Box::new(file)
            }
        };
        let mut chunk = [0_u8; 8192];
        loop {
            if cancelled.load(Ordering::Acquire) {
                return;
            }
            let Ok(count) = source.read(&mut chunk) else {
                return;
            };
            if count == 0 {
                return;
            }
            let mut written = 0;
            while written < count {
                if cancelled.load(Ordering::Acquire) {
                    return;
                }
                let mut fds = [PollFd::new(sink.as_fd(), PollFlags::POLLOUT)];
                match poll(
                    &mut fds,
                    PollTimeout::try_from(Duration::from_millis(50)).unwrap(),
                ) {
                    Ok(0) | Err(nix::errno::Errno::EINTR) => continue,
                    Err(_) => return,
                    Ok(_) => (),
                }
                match sink.write(&chunk[written..count]) {
                    Ok(0) => return,
                    Ok(n) => written += n,
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                        ) =>
                    {
                        continue;
                    }
                    Err(_) => return,
                }
            }
        }
    }
    fn group_signal(group: i32, signal: i32) {
        unsafe {
            nix::libc::kill(-group, signal);
        }
    }
    pub(super) fn run(args: &[OsString]) -> ExitCode {
        let Some((encoded, state)) = options(args) else {
            return ExitCode::SUCCESS;
        };
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return ExitCode::SUCCESS;
        };
        runtime.block_on(async move {
            let (Ok(mut term), Ok(mut interrupt), Ok(mut hangup)) = (signal(SignalKind::terminate()), signal(SignalKind::interrupt()), signal(SignalKind::hangup())) else { return ExitCode::SUCCESS };
            let pool = OperationPool::new();
            let original = resolve_original(&pool, &encoded, &state).await.flatten();
            let cancelled = Arc::new(AtomicBool::new(false));
            let mut reading = Box::pin(collect(&pool, &state, original.is_some(), cancelled.clone()));
            let collected = tokio::select! {
                result = &mut reading => result,
                sig = next_signal(&mut term, &mut interrupt, &mut hangup) => { cancelled.store(true, Ordering::Release); let _ = reading.await; return ExitCode::from((128 + sig) as u8); }
            };
            let Some(collected) = collected else { return ExitCode::SUCCESS };
            let report = collected.report.as_deref().and_then(report);
            let mut child = original.and_then(|command| Command::new("/bin/sh").arg("-c").arg(command).process_group(0).stdin(Stdio::piped()).stdout(Stdio::inherit()).stderr(Stdio::inherit()).spawn().ok());
            let sender = report.map(|report| std::thread::spawn(move || send_report(report)));
            let Some(ref mut child) = child else { if let Some(sender) = sender { let _ = sender.join(); } return ExitCode::SUCCESS };
            let group = child.id() as i32;
            let input = child.stdin.take();
            let pump_cancelled = Arc::new(AtomicBool::new(false));
            let pump = input.zip(collected.data).map(|(sink, data)| {
                let cancelled = pump_cancelled.clone();
                std::thread::spawn(move || pump(sink, data, &cancelled))
            });
            let mut cancelled_signal = None;
            let mut kill_at = None;
            let status = loop {
                match child.try_wait() { Ok(Some(status)) => break Some(status), Ok(None) => (), Err(_) => break None }
                if kill_at.is_some_and(|deadline| Instant::now() >= deadline) { group_signal(group, nix::libc::SIGKILL); kill_at = None; }
                tokio::select! {
                    sig = next_signal(&mut term, &mut interrupt, &mut hangup) => {
                        if cancelled_signal.is_none() { cancelled_signal = Some(sig); pump_cancelled.store(true, Ordering::Release); group_signal(group, sig); kill_at = Some(Instant::now()+Duration::from_secs(1)); }
                    }
                    _ = tokio::time::sleep(Duration::from_millis(20)) => {}
                }
            };
            group_signal(group, nix::libc::SIGKILL);
            pump_cancelled.store(true, Ordering::Release);
            if let Some(pump) = pump { let _ = pump.join(); }
            if let Some(sender) = sender { let _ = sender.join(); }
            let code = cancelled_signal.map(|s| 128+s).or_else(|| status.and_then(|s| s.code().or_else(|| s.signal().map(|s| 128+s)))).unwrap_or(1);
            ExitCode::from(u8::try_from(code).unwrap_or(1))
        })
    }
}
