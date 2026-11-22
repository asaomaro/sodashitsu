use super::Signals;
use sodashitsu_server::runtime::voice::{self, Profile, Worker};
use std::{
    cell::Cell,
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const USAGE: &str = "Usage: soda voice synthesize --python ABS [--python-path ABS]\n       --assets-dir ABS --runtime-dir ABS --data-dir ABS --core-version VERSION\n       --speaker ID --text TEXT --output FILE|-";

struct Options {
    profile: Profile,
    speaker: u32,
    text: String,
    output: PathBuf,
}

impl Options {
    fn parse(args: &[OsString]) -> Option<Self> {
        let [verb, flags @ ..] = args else {
            return None;
        };
        if verb != "synthesize" || !flags.len().is_multiple_of(2) {
            return None;
        }
        let mut values = BTreeMap::new();
        for pair in flags.chunks_exact(2) {
            if values
                .insert(pair[0].to_str()?, pair[1].as_os_str())
                .is_some()
            {
                return None;
            }
        }
        let profile = Profile {
            python: values.remove("--python")?.into(),
            python_path: values.remove("--python-path").map(PathBuf::from),
            assets_dir: values.remove("--assets-dir")?.into(),
            runtime_dir: values.remove("--runtime-dir")?.into(),
            data_dir: values.remove("--data-dir")?.into(),
            version: values.remove("--core-version")?.to_str()?.to_owned(),
        };
        let speaker = values.remove("--speaker")?.to_str()?.parse().ok()?;
        let text = values.remove("--text")?.to_str()?.to_owned();
        let output = values.remove("--output")?;
        if !values.is_empty() || output.is_empty() || voice::validate_text(speaker, &text).is_err()
        {
            return None;
        }
        Some(Self {
            profile,
            speaker,
            text,
            output: output.into(),
        })
    }
}

enum Failure {
    Worker(voice::Error),
    Output(io::Error),
    Signal(u8),
}

impl From<voice::Error> for Failure {
    fn from(error: voice::Error) -> Self {
        Self::Worker(error)
    }
}

pub(super) fn run(args: &[OsString]) -> ExitCode {
    if args == [OsStr::new("--help")] {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let Some(options) = Options::parse(args) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        eprintln!("voice worker runtime unavailable");
        return ExitCode::from(1);
    };
    let result = runtime.block_on(synthesize(options));
    runtime.shutdown_timeout(Duration::from_secs(1));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Output(error)) => {
            eprintln!("could not write voice output: {error}");
            ExitCode::from(1)
        }
        Err(Failure::Signal(code)) => ExitCode::from(code),
        Err(Failure::Worker(error)) => {
            eprintln!("{error}");
            ExitCode::from(match error {
                voice::Error::InvalidConfig | voice::Error::InvalidRequest => 2,
                _ => 1,
            })
        }
    }
}

async fn synthesize(options: Options) -> Result<(), Failure> {
    let mut signals = Signals::new().map_err(|_| voice::Error::Launch)?;
    let stopped = Cell::new(None);
    let cancel_start = async { stopped.set(Some(signals.wait().await)) };
    let result = Worker::start_cancellable(&options.profile, cancel_start).await;
    let mut worker = match (stopped.get(), result) {
        (Some(code), Err(voice::Error::Cancelled)) => return Err(Failure::Signal(code)),
        (_, result) => result?,
    };
    let wav = tokio::select! {
        biased;
        code = signals.wait() => {
            worker.abort().await?;
            return Err(Failure::Signal(code));
        }
        result = worker.synthesize(options.speaker, &options.text) => result?,
    };
    let shutdown = worker.shutdown();
    tokio::pin!(shutdown);
    tokio::select! {
        biased;
        code = signals.wait() => {
            shutdown.await?;
            return Err(Failure::Signal(code));
        }
        result = &mut shutdown => result?,
    }

    let cancelled = Arc::new(AtomicBool::new(false));
    let output_cancelled = cancelled.clone();
    let output =
        tokio::task::spawn_blocking(move || output(&options.output, &wav, &output_cancelled));
    tokio::select! {
        biased;
        code = signals.wait() => {
            cancelled.store(true, Ordering::Release);
            Err(Failure::Signal(code))
        }
        result = output => result.map_err(|error| Failure::Output(io::Error::other(error)))?
            .map_err(Failure::Output),
    }
}

fn output(path: &Path, wav: &[u8], cancelled: &AtomicBool) -> io::Result<()> {
    let ensure_current = || {
        if cancelled.load(Ordering::Acquire) {
            Err(io::Error::from(io::ErrorKind::Interrupted))
        } else {
            Ok(())
        }
    };
    ensure_current()?;
    if path == Path::new("-") {
        let mut stdout = io::stdout().lock();
        for chunk in wav.chunks(8192) {
            ensure_current()?;
            stdout.write_all(chunk)?;
        }
        return stdout.flush();
    }
    let directory = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = tempfile::Builder::new()
        .prefix(".soda-voice-")
        .tempfile_in(directory)?;
    temporary.write_all(wav)?;
    ensure_current()?;
    temporary.persist(path).map_err(|failure| failure.error)?;
    Ok(())
}
