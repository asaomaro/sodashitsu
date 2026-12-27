//! Local inert package commands. Accepted IO is observed through actual settlement.
use serde_json::{Value, json};
use sodashitsu_extension_package::{
    Error as FormatError,
    io::{Store, Work},
    managed::{self, ConfigLocation},
};
use sodashitsu_persist::{
    Error, Kind, TargetEffect,
    operation::{OperationPool, Outcome, Settlement},
};
use std::{
    ffi::OsString,
    future::Future,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};

enum Command {
    Pack {
        source: PathBuf,
        output: PathBuf,
    },
    Inspect {
        input: PathBuf,
    },
    Install {
        input: PathBuf,
        location: ConfigLocation,
    },
    List {
        location: ConfigLocation,
    },
    Change {
        id: managed::ManagedId,
        action: managed::Action,
        location: ConfigLocation,
    },
}
struct Options {
    command: Command,
    timeout: Duration,
}
struct Reply {
    code: u8,
    value: Value,
    effect: TargetEffect,
    cleanup: bool,
}
fn effect(value: TargetEffect) -> &'static str {
    match value {
        TargetEffect::None => "none",
        TargetEffect::Unknown => "unknown",
        TargetEffect::Replaced => "replaced",
    }
}
fn none() -> Settlement {
    Settlement {
        effect: TargetEffect::None,
        cleanup_incomplete: false,
        cleanup_os_code: None,
        cancel_cause: None,
    }
}
impl Reply {
    fn error(name: &str, kind: &str, code: u8, state: Settlement) -> Self {
        Self {
            code,
            value: json!({"error":{"name":name,"kind":kind,"message":"package operation did not complete successfully"},"effect":effect(state.effect),"cleanup_incomplete":state.cleanup_incomplete}),
            effect: state.effect,
            cleanup: state.cleanup_incomplete,
        }
    }
    fn input() -> Self {
        Self::error("InputError", "arguments", 2, none())
    }
    fn persistence(error: Error, state: Settlement) -> Self {
        let state = Settlement {
            effect: state.effect.max(error.effect),
            cleanup_incomplete: state.cleanup_incomplete || error.cleanup_incomplete,
            ..state
        };
        let code = match error.kind {
            Kind::TimedOut => 124,
            Kind::Cancelled => 130,
            Kind::InvalidPath
            | Kind::InvalidLimit
            | Kind::InvalidTimeout
            | Kind::ConditionChanged => 2,
            _ => 1,
        };
        let mut reply = Self::error(
            "PersistenceError",
            &format!("{:?}", error.kind),
            code,
            state,
        );
        reply.value["error"]["stage"] = json!(format!("{:?}", error.stage));
        reply
    }
    fn format(error: FormatError, state: Settlement) -> Self {
        Self::error("PackageError", &format!("{error:?}"), 2, state)
    }
    fn management(error: managed::Error, state: Settlement) -> Self {
        use sodashitsu_extension_host::store::StoreError;
        match error {
            managed::Error::Format(error) => Self::format(error, state),
            managed::Error::Persistence(error) => Self::persistence(error, state),
            managed::Error::Registration(error) => {
                let code = match error {
                    StoreError::Persistence(error) => return Self::persistence(error, state),
                    StoreError::ConfigurationChanged
                    | StoreError::EntryExists
                    | StoreError::EntryMissing
                    | StoreError::InvalidInput
                    | StoreError::TooLarge
                    | StoreError::ConfigurationInvalid
                    | StoreError::ConfigurationUnsafe => 2,
                    _ => 1,
                };
                Self::error("RegistrationError", &format!("{error:?}"), code, state)
            }
            error => Self::error("PackageManagementError", &format!("{error:?}"), 2, state),
        }
    }
    fn artifact(mut self, artifact: managed::ArtifactReport) -> Self {
        self.value["artifact"] = serde_json::to_value(artifact).expect("artifact serialization");
        self
    }
    fn success(mut value: Value, state: Settlement) -> Self {
        if state.cleanup_incomplete {
            return Self::error("PersistenceError", "CleanupIncomplete", 1, state);
        }
        if state.effect == TargetEffect::Unknown {
            return Self::error("PersistenceError", "OutcomeUnknown", 1, state);
        }
        value["effect"] = json!(effect(state.effect));
        value["cleanup_incomplete"] = json!(false);
        Self {
            code: 0,
            value,
            effect: state.effect,
            cleanup: false,
        }
    }
    fn emit(self) -> ExitCode {
        let result = if self.code == 0 {
            write_value(io::stdout().lock(), &self.value)
        } else {
            write_value(io::stderr().lock(), &self.value)
        };
        if result.is_ok() {
            return ExitCode::from(self.code);
        }
        let mut failed = Self::error(
            "OutputError",
            "write",
            1,
            Settlement {
                effect: self.effect,
                cleanup_incomplete: self.cleanup,
                ..none()
            },
        );
        if let Some(artifact) = self.value.get("artifact") {
            failed.value["artifact"] = artifact.clone();
        }
        let _ = write_value(io::stderr().lock(), &failed.value);
        ExitCode::from(1)
    }
}
fn write_value(mut output: impl Write, value: &Value) -> io::Result<()> {
    writeln!(output, "{value}")?;
    output.flush()
}
fn absolute(value: &OsString) -> Result<PathBuf, Reply> {
    if value.is_empty() || value.len() > 4096 {
        return Err(Reply::input());
    }
    let path = PathBuf::from(value);
    let path = if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .map_err(|_| Reply::input())?
            .join(path)
    };
    if path.as_os_str().len() > 4096 {
        return Err(Reply::input());
    }
    Ok(path)
}
fn parse(args: &[OsString]) -> Result<Options, Reply> {
    if args.first().is_some_and(|a| a == "plugin")
        && args.get(1).is_some_and(|a| {
            matches!(
                a.to_str(),
                Some("install" | "list" | "enable" | "disable" | "remove")
            )
        })
    {
        return parse_management(args);
    }
    if args.len() < 3 || args.len() > 7 || args[0] != "plugin" {
        return Err(Reply::input());
    }
    let pack = args[1] == "pack";
    if !pack && args[1] != "inspect" {
        return Err(Reply::input());
    }
    let input = absolute(&args[2])?;
    let mut output = None;
    let mut timeout = None;
    let mut index = 3;
    while index < args.len() {
        let value = args.get(index + 1).ok_or_else(Reply::input)?;
        if args[index] == "--out" && pack && output.is_none() {
            output = Some(absolute(value)?);
        } else if args[index] == "--timeout-ms" && timeout.is_none() {
            let value = value.to_str().ok_or_else(Reply::input)?;
            if value.is_empty() || value.len() > 6 || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(Reply::input());
            }
            let value = value.parse::<u64>().map_err(|_| Reply::input())?;
            if !(1..=120000).contains(&value) {
                return Err(Reply::input());
            }
            timeout = Some(Duration::from_millis(value));
        } else {
            return Err(Reply::input());
        }
        index += 2;
    }
    let command = if pack {
        Command::Pack {
            source: input,
            output: output.ok_or_else(Reply::input)?,
        }
    } else {
        Command::Inspect { input }
    };
    Ok(Options {
        command,
        timeout: timeout.unwrap_or(Duration::from_secs(10)),
    })
}
fn parse_management(args: &[OsString]) -> Result<Options, Reply> {
    if args.len() > 7 {
        return Err(Reply::input());
    }
    let install = args[1] == "install";
    let action = match args[1].to_str() {
        Some("enable") => Some(managed::Action::Enable),
        Some("disable") => Some(managed::Action::Disable),
        Some("remove") => Some(managed::Action::Remove),
        _ => None,
    };
    let input = if install {
        Some(absolute(args.get(2).ok_or_else(Reply::input)?)?)
    } else {
        None
    };
    let id = if action.is_some() {
        let value = args
            .get(2)
            .and_then(|value| value.to_str())
            .ok_or_else(Reply::input)?;
        Some(managed::ManagedId::parse(value).map_err(|_| Reply::input())?)
    } else {
        None
    };
    let mut index = if install || action.is_some() { 3 } else { 2 };
    let mut location = None;
    let mut timeout = None;
    while index < args.len() {
        let value = args.get(index + 1).ok_or_else(Reply::input)?;
        if args[index] == "--state-dir" && location.is_none() {
            location = Some(ConfigLocation::User {
                directory: absolute(value)?,
            });
        } else if args[index] == "--project-dir" && location.is_none() {
            location = Some(ConfigLocation::Project {
                root: absolute(value)?,
            });
        } else if args[index] == "--timeout-ms" && timeout.is_none() {
            let value = value.to_str().ok_or_else(Reply::input)?;
            if value.is_empty() || value.len() > 6 || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(Reply::input());
            }
            let value = value.parse::<u64>().map_err(|_| Reply::input())?;
            if !(1..=120000).contains(&value) {
                return Err(Reply::input());
            }
            timeout = Some(Duration::from_millis(value));
        } else {
            return Err(Reply::input());
        }
        index += 2;
    }
    let location = location.ok_or_else(Reply::input)?;
    let command = match input {
        Some(input) => Command::Install { input, location },
        None => match (id, action) {
            (Some(id), Some(action)) => Command::Change {
                id,
                action,
                location,
            },
            (None, None) => Command::List { location },
            _ => return Err(Reply::input()),
        },
    };
    Ok(Options {
        command,
        timeout: timeout.unwrap_or(Duration::from_secs(10)),
    })
}
async fn observe<T>(
    operation: Work<T>,
    signal: impl Future<Output = Result<u8, ()>>,
    render: impl FnOnce(T) -> Value,
) -> Reply {
    observe_with(operation, signal, render, Reply::format).await
}
async fn observe_with<T, E>(
    operation: sodashitsu_persist::operation::Operation<Result<T, E>>,
    signal: impl Future<Output = Result<u8, ()>>,
    render: impl FnOnce(T) -> Value,
    domain_error: impl FnOnce(E, Settlement) -> Reply,
) -> Reply {
    let monitor = operation.cancellation();
    let mut wait = Box::pin(operation.wait());
    let mut interruption = None;
    let outcome = tokio::select! {biased;
        received=signal=>{interruption=Some(received);monitor.cancel();wait.await},
        outcome=&mut wait=>outcome,
    };
    let mut timed_out = matches!(&outcome, Outcome::TimedOut(_));
    let result = match outcome {
        Outcome::Finished(result) => result,
        Outcome::CommitInProgress(pending) => {
            timed_out = true;
            pending.wait().await
        }
        Outcome::Cancelled(state) | Outcome::TimedOut(state) => {
            let settled = state.settled().await;
            if let Some(signal) = interruption {
                return interrupted(signal, settled);
            }
            return Reply::error(
                "PersistenceError",
                if timed_out { "TimedOut" } else { "Cancelled" },
                if timed_out { 124 } else { 130 },
                settled,
            );
        }
    };
    let settled = monitor.settled().await;
    if let Some(signal) = interruption {
        return interrupted(signal, settled);
    }
    if timed_out {
        return Reply::error("PersistenceError", "TimedOut", 124, settled);
    }
    match result {
        Ok(Ok(value)) => Reply::success(render(value), settled),
        Ok(Err(error)) => domain_error(error, settled),
        Err(error) => Reply::persistence(error, settled),
    }
}
fn interrupted(signal: Result<u8, ()>, state: Settlement) -> Reply {
    match signal {
        Ok(130) => Reply::error("Interrupted", "SIGINT", 130, state),
        Ok(143) => Reply::error("Interrupted", "SIGTERM", 143, state),
        _ => Reply::error("SignalError", "watch", 1, state),
    }
}
async fn start<T, F: Future<Output = Result<u8, ()>>>(
    setup: impl FnOnce() -> Result<F, Reply>,
    admit: impl FnOnce() -> Result<Work<T>, Error>,
    render: impl FnOnce(T) -> Value,
) -> Reply {
    let signal = match setup() {
        Ok(signal) => signal,
        Err(reply) => return reply,
    };
    let operation = match admit() {
        Ok(operation) => operation,
        Err(error) => return Reply::persistence(error, none()),
    };
    observe(operation, signal, render).await
}
#[cfg(unix)]
fn signals() -> Result<impl Future<Output = Result<u8, ()>>, Reply> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut interrupt = signal(SignalKind::interrupt())
        .map_err(|_| Reply::error("SignalError", "setup", 1, none()))?;
    let mut terminate = signal(SignalKind::terminate())
        .map_err(|_| Reply::error("SignalError", "setup", 1, none()))?;
    Ok(async move {
        tokio::select! {value=interrupt.recv()=>value.map(|_|130).ok_or(()),value=terminate.recv()=>value.map(|_|143).ok_or(())}
    })
}
#[cfg(not(unix))]
fn signals() -> Result<impl Future<Output = Result<u8, ()>>, Reply> {
    Ok(async move {
        tokio::signal::ctrl_c().await.map(|()| 130).map_err(|_| ())
    })
}
async fn execute(options: Options) -> Reply {
    let pool = match OperationPool::with_limit(1) {
        Ok(pool) => pool,
        Err(error) => return Reply::persistence(error, none()),
    };
    let store = Store::with_timeout(pool.clone(), options.timeout);
    match options.command {
        Command::Pack { source, output } => {
            start(
                signals,
                || store.pack(source, output),
                |report| {
                    let mut value =
                        serde_json::to_value(report).expect("package report serialization");
                    value["status"] = json!("packed");
                    value
                },
            )
            .await
        }
        Command::Inspect { input } => {
            start(
                signals,
                || store.inspect(input),
                |metadata| {
                    let mut value =
                        serde_json::to_value(metadata).expect("package metadata serialization");
                    value["status"] = json!("verified");
                    value
                },
            )
            .await
        }
        Command::Install { input, location } => {
            let signal = match signals() {
                Ok(signal) => signal,
                Err(reply) => return reply,
            };
            let store = managed::Store::with_timeout(pool, options.timeout);
            let accepted = match store.install(location, input) {
                Ok(accepted) => accepted,
                Err(error) => return Reply::persistence(error, none()),
            };
            let reply = observe_with(
                accepted.operation,
                signal,
                |report| {
                    let mut value =
                        serde_json::to_value(report).expect("installation serialization");
                    value["status"] = json!("installed");
                    value
                },
                Reply::management,
            )
            .await;
            reply.artifact(accepted.artifact.snapshot())
        }
        Command::List { location } => {
            let signal = match signals() {
                Ok(signal) => signal,
                Err(reply) => return reply,
            };
            let store = managed::Store::with_timeout(pool, options.timeout);
            let operation = match store.list(location) {
                Ok(operation) => operation,
                Err(error) => return Reply::persistence(error, none()),
            };
            observe_with(
                operation,
                signal,
                |report| {
                    let mut value =
                        serde_json::to_value(report).expect("package list serialization");
                    value["status"] = json!("listed");
                    value
                },
                Reply::management,
            )
            .await
        }
        Command::Change {
            id,
            action,
            location,
        } => {
            let signal = match signals() {
                Ok(signal) => signal,
                Err(reply) => return reply,
            };
            let store = managed::Store::with_timeout(pool, options.timeout);
            let operation = match store.change(location, id, action) {
                Ok(operation) => operation,
                Err(error) => return Reply::persistence(error, none()),
            };
            observe_with(
                operation,
                signal,
                |report| {
                    let status = match report.action {
                        managed::Action::Enable => "enabled",
                        managed::Action::Disable => "disabled",
                        managed::Action::Remove => "removed",
                    };
                    let mut value =
                        serde_json::to_value(report).expect("package change serialization");
                    value["status"] = json!(status);
                    value
                },
                Reply::management,
            )
            .await
        }
    }
}
pub(super) fn run(args: &[OsString]) -> ExitCode {
    let options = match parse(args) {
        Ok(options) => options,
        Err(reply) => return reply.emit(),
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => return Reply::error("RuntimeError", "setup", 1, none()).emit(),
    };
    runtime.block_on(execute(options)).emit()
}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    use super::*;
    use sodashitsu_persist::{
        atomic::{CommitMode, PreparedWrite},
        file::ParentDir,
        operation::CancelDecision,
    };
    use std::{
        fs,
        os::unix::fs::DirBuilderExt,
        sync::{
            Arc, Condvar, Mutex,
            atomic::{AtomicUsize, Ordering},
        },
    };
    use tokio::sync::oneshot;
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "soda-package-driver-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    struct Gate(Arc<(Mutex<bool>, Condvar)>);
    impl Gate {
        fn new() -> (Self, Arc<dyn Fn() + Send + Sync>, oneshot::Receiver<()>) {
            let state = Arc::new((Mutex::new(false), Condvar::new()));
            let cloned = state.clone();
            let (send, receive) = oneshot::channel();
            let send = Mutex::new(Some(send));
            let hook = Arc::new(move || {
                if let Some(send) = send.lock().unwrap().take() {
                    let _ = send.send(());
                }
                let (lock, changed) = &*cloned;
                let mut released = lock.lock().unwrap();
                while !*released {
                    released = changed.wait(released).unwrap();
                }
            });
            (Self(state), hook, receive)
        }
        fn release(&self) {
            let (lock, changed) = &*self.0;
            *lock.lock().unwrap() = true;
            changed.notify_all();
        }
    }
    impl Drop for Gate {
        fn drop(&mut self) {
            self.release();
        }
    }
    fn job(
        pool: &OperationPool,
        path: PathBuf,
        inside: bool,
        hook: Arc<dyn Fn() + Send + Sync>,
    ) -> Work<Value> {
        pool.start(Duration::from_secs(60), move |ctx| {
            let parent = ParentDir::open(ctx, &path)?;
            let prepared = PreparedWrite::prepare(
                ctx,
                &parent,
                std::path::Path::new("artifact"),
                b"committed",
            )?;
            if !inside {
                hook();
            }
            prepared.commit_with_check(ctx, None, CommitMode::CreateOnly, || {
                if inside {
                    hook();
                }
                Ok(())
            })?;
            Ok(Ok(json!({"status":"packed"})))
        })
        .unwrap()
    }
    #[tokio::test]
    async fn signal_setup_failure_never_admits_an_operation() {
        let reply = start::<(), std::future::Ready<Result<u8, ()>>>(
            || Err(Reply::error("SignalError", "setup", 1, none())),
            || {
                panic!("operation admitted before signal setup");
            },
            |_| json!({}),
        )
        .await;
        assert_eq!(reply.code, 1);
        assert_eq!(reply.value["error"]["kind"], "setup");
        assert_eq!(reply.effect, TargetEffect::None);
    }
    #[tokio::test]
    async fn interrupt_before_commit_waits_for_real_cleanup_before_returning() {
        for signal in [130, 143] {
            let temp = Temp::new();
            let pool = OperationPool::with_limit(1).unwrap();
            let (gate, hook, entered) = Gate::new();
            let operation = job(&pool, temp.0.clone(), false, hook);
            let monitor = operation.cancellation();
            let (send, receive) = oneshot::channel();
            let observed = tokio::spawn(observe(
                operation,
                async move { receive.await.unwrap() },
                |value| value,
            ));
            entered.await.unwrap();
            send.send(Ok(signal)).unwrap();
            tokio::task::yield_now().await;
            assert_eq!(monitor.cancel(), CancelDecision::AlreadyCancelled);
            assert_eq!(pool.in_flight(), 1);
            assert!(!observed.is_finished());
            gate.release();
            let reply = observed.await.unwrap();
            assert_eq!(reply.code, signal);
            assert_eq!(reply.effect, TargetEffect::None);
            assert!(!reply.cleanup);
            assert_eq!(pool.in_flight(), 0);
            assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
        }
    }
    #[tokio::test]
    async fn interrupt_inside_commit_waits_and_preserves_the_published_effect() {
        let temp = Temp::new();
        let pool = OperationPool::with_limit(1).unwrap();
        let (gate, hook, entered) = Gate::new();
        let operation = job(&pool, temp.0.clone(), true, hook);
        let (send, receive) = oneshot::channel();
        let observed = tokio::spawn(observe(
            operation,
            async move { receive.await.unwrap() },
            |value| value,
        ));
        entered.await.unwrap();
        send.send(Ok(143)).unwrap();
        tokio::task::yield_now().await;
        assert!(!observed.is_finished());
        assert_eq!(pool.in_flight(), 1);
        gate.release();
        let reply = observed.await.unwrap();
        assert_eq!(reply.code, 143);
        assert_eq!(reply.effect, TargetEffect::Replaced);
        assert_eq!(reply.value["effect"], "replaced");
        assert_eq!(fs::read(temp.0.join("artifact")).unwrap(), b"committed");
        assert_eq!(pool.in_flight(), 0);
    }
    #[tokio::test(start_paused = true)]
    async fn deadline_before_commit_waits_for_cleanup_and_is_not_success() {
        let temp = Temp::new();
        let pool = OperationPool::with_limit(1).unwrap();
        let (gate, hook, entered) = Gate::new();
        let operation = job(&pool, temp.0.clone(), false, hook);
        let monitor = operation.cancellation();
        let observed = tokio::spawn(observe(
            operation,
            std::future::pending::<Result<u8, ()>>(),
            |value| value,
        ));
        entered.await.unwrap();
        tokio::time::advance(Duration::from_secs(61)).await;
        tokio::task::yield_now().await;
        assert_eq!(monitor.cancel(), CancelDecision::AlreadyCancelled);
        assert!(!observed.is_finished());
        assert_eq!(pool.in_flight(), 1);
        gate.release();
        let reply = observed.await.unwrap();
        assert_eq!(reply.code, 124);
        assert_eq!(reply.effect, TargetEffect::None);
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
        assert_eq!(pool.in_flight(), 0);
    }
    #[tokio::test(start_paused = true)]
    async fn deadline_inside_commit_preserves_publication_and_returns_124() {
        let temp = Temp::new();
        let pool = OperationPool::with_limit(1).unwrap();
        let (gate, hook, entered) = Gate::new();
        let operation = job(&pool, temp.0.clone(), true, hook);
        let observed = tokio::spawn(observe(
            operation,
            std::future::pending::<Result<u8, ()>>(),
            |value| value,
        ));
        entered.await.unwrap();
        tokio::time::advance(Duration::from_secs(61)).await;
        tokio::task::yield_now().await;
        assert!(!observed.is_finished());
        assert_eq!(pool.in_flight(), 1);
        gate.release();
        let reply = observed.await.unwrap();
        assert_eq!(reply.code, 124);
        assert_eq!(reply.effect, TargetEffect::Replaced);
        assert_eq!(reply.value["effect"], "replaced");
        assert_eq!(fs::read(temp.0.join("artifact")).unwrap(), b"committed");
        assert_eq!(pool.in_flight(), 0);
    }
}
