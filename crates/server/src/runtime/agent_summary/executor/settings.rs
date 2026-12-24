use super::Failure;
#[cfg(unix)]
use nix::unistd::geteuid;
use sodashitsu_persist::{
    Kind,
    atomic::PreparedWrite,
    file::{BoundedFile, Identity, ParentDir, ReadPolicy},
    operation::{Context, Operation, OperationPool, Outcome},
};
use std::{
    fs::{self, DirBuilder},
    io,
    path::{Path, PathBuf},
    time::Duration,
};

const CONFIG_LIMIT: usize = 256 * 1024;
const SETTINGS: &[&str] = &["model", "model_provider", "model_providers"];

const TIMEOUT: Duration = Duration::from_secs(5);

struct Configuration {
    identity: Identity,
    settings: String,
    auth: Option<Vec<u8>>,
}

pub(super) async fn prepare(
    pool: &OperationPool,
    source: Option<PathBuf>,
    dedicated: PathBuf,
) -> Result<(), Failure> {
    let configuration = settle(
        pool.start(TIMEOUT, {
            let dedicated = dedicated.clone();
            move |context| Ok(configuration(context, source.as_deref(), &dedicated))
        })
        .map_err(Failure::context)?,
    )
    .await?;
    let identity = configuration.identity;
    settle(
        pool.start(TIMEOUT, {
            let dedicated = dedicated.clone();
            move |context| {
                Ok(update_auth(
                    context,
                    &dedicated,
                    identity,
                    configuration.auth,
                ))
            }
        })
        .map_err(Failure::context)?,
    )
    .await?;
    settle(
        pool.start(TIMEOUT, move |context| {
            Ok(open_home(context, &dedicated, identity).and_then(|parent| {
                save(
                    context,
                    &parent,
                    "config.toml",
                    configuration.settings.as_bytes(),
                )
            }))
        })
        .map_err(Failure::context)?,
    )
    .await
}

async fn settle<T: Send + 'static>(operation: Operation<Result<T, Failure>>) -> Result<T, Failure> {
    let cancellation = operation.cancellation();
    let result = match operation.wait().await {
        Outcome::Finished(result) => result.map_err(Failure::context).and_then(|result| result),
        Outcome::CommitInProgress(pending) => pending
            .wait()
            .await
            .map_err(Failure::context)
            .and_then(|result| result),
        Outcome::Cancelled(_) => Err(Failure::Cancelled),
        Outcome::TimedOut(_) => Err(Failure::TimedOut),
    };
    cancellation.settled().await;
    result
}

fn configuration(
    context: &Context,
    source: Option<&Path>,
    dedicated: &Path,
) -> Result<Configuration, Failure> {
    context.ensure_live().map_err(Failure::context)?;
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(dedicated) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(Failure::Config),
    }
    let info = fs::symlink_metadata(dedicated).map_err(|_| Failure::Config)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if !info.is_dir() || info.uid() != geteuid().as_raw() || info.mode() & 0o077 != 0 {
            return Err(Failure::Config);
        }
    }
    #[cfg(not(unix))]
    if !info.is_dir() {
        return Err(Failure::Config);
    }
    let parent = ParentDir::open(context, dedicated).map_err(Failure::context)?;
    let inherited = |filename| {
        source
            .map(|path| optional(context, &path.join(filename)))
            .transpose()
            .map(Option::flatten)
    };
    let mut config = toml::Table::new();
    if let Some(bytes) = inherited("config.toml")? {
        let text = std::str::from_utf8(&bytes).map_err(|_| Failure::Config)?;
        let parsed = text.parse::<toml::Table>().map_err(|_| Failure::Config)?;
        for key in SETTINGS {
            if let Some(value) = parsed.get(*key) {
                config.insert((*key).to_owned(), value.clone());
            }
        }
    }
    config.insert("web_search".into(), "disabled".into());
    config.insert("approval_policy".into(), "never".into());
    config.insert("sandbox_mode".into(), "read-only".into());
    let config = toml::to_string(&config).map_err(|_| Failure::Config)?;
    if config.len() > CONFIG_LIMIT {
        return Err(Failure::Config);
    }
    Ok(Configuration {
        identity: parent.identity(),
        settings: config,
        auth: inherited("auth.json")?,
    })
}

fn open_home<'a>(
    context: &'a Context,
    dedicated: &Path,
    identity: Identity,
) -> Result<ParentDir<'a>, Failure> {
    let parent = ParentDir::open(context, dedicated).map_err(Failure::context)?;
    if parent.identity() != identity {
        return Err(Failure::Config);
    }
    Ok(parent)
}

fn update_auth(
    context: &Context,
    dedicated: &Path,
    identity: Identity,
    auth: Option<Vec<u8>>,
) -> Result<(), Failure> {
    let parent = open_home(context, dedicated, identity)?;
    if let Some(auth) = auth {
        return save(context, &parent, "auth.json", &auth);
    }
    parent.verify_current(context).map_err(Failure::context)?;
    match fs::remove_file(dedicated.join("auth.json")) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(Failure::Config),
    }
}

fn save(
    context: &Context,
    parent: &ParentDir<'_>,
    filename: &str,
    content: &[u8],
) -> Result<(), Failure> {
    let write = PreparedWrite::prepare(context, parent, Path::new(filename), content)
        .map_err(Failure::context)?;
    let report = write.commit(context, None).map_err(Failure::context)?;
    if !report.replaced || report.cleanup_incomplete {
        return Err(Failure::Config);
    }
    Ok(())
}

fn optional(context: &Context, path: &Path) -> Result<Option<Vec<u8>>, Failure> {
    let policy = ReadPolicy::private(CONFIG_LIMIT).map_err(Failure::context)?;
    match BoundedFile::open(context, path, policy) {
        Ok(file) => file
            .read_stable(context)
            .map(Some)
            .map_err(Failure::context),
        Err(error) if error.kind == Kind::Io(io::ErrorKind::NotFound) => Ok(None),
        Err(error) => Err(Failure::context(error)),
    }
}
