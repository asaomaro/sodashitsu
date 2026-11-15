use crate::{
    registration::{Document, Entry, FILE_BYTES, Scope},
    store::{code, interrupted},
};
use sodashitsu_persist::{
    Error, Kind, Result, Stage,
    file::{self, BoundedFile, FileType, ReadPolicy},
    operation::{Context, Operation, OperationPool},
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
/// A validated current configuration, never permission to execute.
#[derive(Default, Debug)]
pub struct ConfigLoad {
    pub entries: Vec<Entry>,
    pub problem: Option<String>,
    pub warning: Option<String>,
}
impl ConfigLoad {
    pub(crate) fn rejected(reason: impl std::fmt::Display) -> Self {
        Self {
            problem: Some(format!("extensions.json: {reason}")),
            ..Default::default()
        }
    }
}
/// All clones share the caller-provided host pool. IO errors become safe problems;
/// cancellation/unsupported backends remain operation errors and cannot be cached as empty.
#[derive(Clone)]
pub struct ConfigStore {
    pool: OperationPool,
    timeout: Duration,
}
impl ConfigStore {
    pub fn new(pool: OperationPool) -> Self {
        Self {
            pool,
            timeout: Duration::from_secs(2),
        }
    }
    pub fn with_timeout(pool: OperationPool, timeout: Duration) -> Self {
        Self { pool, timeout }
    }
    pub fn load_user(&self, path: PathBuf) -> Result<Operation<ConfigLoad>> {
        self.pool
            .start(self.timeout, move |ctx| load_user(ctx, &path))
    }
    /// Root is the canonical workspace root returned by resolve_project_root.
    pub fn load_project(&self, root: PathBuf) -> Result<Operation<ProjectLoad>> {
        self.pool
            .start(self.timeout, move |ctx| load_project(ctx, &root))
    }
}
impl std::fmt::Debug for ConfigStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigStore")
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}
pub struct ProjectLoad {
    pub config: ConfigLoad,
    pub path: PathBuf,
    pub group_writable: bool,
}
impl std::fmt::Debug for ProjectLoad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectLoad")
            .field("config", &self.config)
            .field("group_writable", &self.group_writable)
            .finish_non_exhaustive()
    }
}
fn size_problem() -> String {
    format!("大きすぎます（{FILE_BYTES} バイトまで）")
}
fn opened_problem(error: Error) -> String {
    match error.kind {
        Kind::Symlink => {
            "シンボリックリンクは使えません（ファイルそのものを置いてください）".to_owned()
        }
        Kind::NotRegular => "通常のファイルではありません".to_owned(),
        Kind::WrongOwner => "サーバを動かしているユーザーの持ち物ではありません".to_owned(),
        Kind::Permissions => {
            "グループかその他のユーザーが書き込めます（chmod 600 にしてください）".to_owned()
        }
        Kind::TooLarge => size_problem(),
        _ if error.stage == Stage::Open => format!("開けません（{}）", code(error)),
        _ => format!("読めません（{}）", code(error)),
    }
}
fn decode(bytes: &[u8], scope: Scope) -> ConfigLoad {
    match Document::parse(bytes, scope) {
        Ok(document) => ConfigLoad {
            entries: document.entries().to_vec(),
            ..Default::default()
        },
        Err(error) => ConfigLoad::rejected(error),
    }
}
pub fn load_user(context: &Context, path: &Path) -> Result<ConfigLoad> {
    let policy = ReadPolicy::private(FILE_BYTES)?;
    let file = match BoundedFile::open(context, path, policy) {
        Ok(file) => file,
        Err(e) if interrupted(e) => return Err(e),
        Err(e) if e.os_code == Some(2) => return Ok(ConfigLoad::default()),
        Err(e) => return Ok(ConfigLoad::rejected(opened_problem(e))),
    };
    let meta = file.metadata();
    let bytes = match file.read(context) {
        Ok(bytes) => bytes,
        Err(e) if interrupted(e) => return Err(e),
        Err(e) => return Ok(ConfigLoad::rejected(opened_problem(e))),
    };
    let mut result = decode(&bytes, Scope::User);
    if result.problem.is_none() && meta.mode & 0o044 != 0 {
        result.warning = Some(
            "extensions.json はグループかその他のユーザーが読めます（chmod 600 を勧めます）"
                .to_owned(),
        );
    }
    Ok(result)
}
fn project(root: &Path, config: ConfigLoad, group_writable: bool) -> ProjectLoad {
    ProjectLoad {
        config,
        path: root.join(".soda/extensions.json"),
        group_writable,
    }
}
fn fail(root: &Path, problem: impl std::fmt::Display, group: bool) -> ProjectLoad {
    project(root, ConfigLoad::rejected(problem), group)
}
/// Follows metadata links exactly for root/ancestors. .soda itself is lstat-only.
fn followed_metadata(context: &Context, path: &Path) -> Result<file::Metadata> {
    let real = file::canonicalize(context, path)?;
    file::metadata(context, &real)
}
pub fn load_project(context: &Context, root: &Path) -> Result<ProjectLoad> {
    let uid = file::current_uid()?;
    context.ensure_live()?;
    let directory = root.join(".soda");
    let path = directory.join("extensions.json");
    let mut group = false;
    let dir = match file::metadata(context, &directory) {
        Ok(meta) => meta,
        Err(e) if interrupted(e) => return Err(e),
        Err(e) if matches!(e.os_code, Some(2 | 20)) => {
            return Ok(project(root, ConfigLoad::default(), group));
        }
        Err(e) => {
            return Ok(fail(
                root,
                format!(".soda を調べられません（{}）", code(e)),
                group,
            ));
        }
    };
    if dir.file_type == FileType::Symlink {
        return Ok(fail(
            root,
            ".soda がリンクです（リンクの先は読みません）",
            group,
        ));
    }
    if dir.file_type != FileType::Directory {
        return Ok(fail(root, ".soda がディレクトリではありません", group));
    }
    let file = match BoundedFile::open(
        context,
        &path,
        ReadPolicy {
            max_bytes: FILE_BYTES,
            expected_uid: None,
            forbidden_mode: 0,
        },
    ) {
        Ok(file) => file,
        Err(e) if interrupted(e) => return Err(e),
        Err(e) if e.os_code == Some(2) => return Ok(project(root, ConfigLoad::default(), group)),
        Err(e) => return Ok(fail(root, opened_problem(e), group)),
    };
    let root_meta = match followed_metadata(context, root) {
        Ok(m) => m,
        Err(e) if interrupted(e) => return Err(e),
        Err(e) => return Ok(fail(root, format!("読めません（{}）", code(e)), group)),
    };
    for meta in [root_meta, dir, file.metadata()] {
        if meta.uid != uid {
            return Ok(fail(
                root,
                "ほかの利用者が書ける場所の設定は、読みません（持ち主がサーバを動かしているユーザーではありません）",
                group,
            ));
        }
        if meta.mode & 0o002 != 0 {
            return Ok(fail(
                root,
                "ほかの利用者が書ける場所の設定は、読みません（だれでも書き込めます）",
                group,
            ));
        }
        if meta.mode & 0o020 != 0 {
            group = true;
        }
    }
    let mut ancestor = root.parent().unwrap_or(root);
    loop {
        let meta = match followed_metadata(context, ancestor) {
            Ok(m) => m,
            Err(e) if interrupted(e) => return Err(e),
            Err(e) => {
                return Ok(fail(
                    root,
                    format!("根より上を調べられません（{}）", code(e)),
                    group,
                ));
            }
        };
        let sticky = meta.mode & 0o1000 != 0;
        if meta.uid != uid && meta.uid != 0 {
            return Ok(fail(
                root,
                "ほかの利用者が差し替えられる場所のリポジトリの設定は、読みません（根より上の持ち主が自分でも root でもありません）",
                group,
            ));
        }
        if meta.mode & 0o002 != 0 && !sticky {
            return Ok(fail(
                root,
                "ほかの利用者が差し替えられる場所のリポジトリの設定は、読みません（根より上にだれでも書けるディレクトリがあります）",
                group,
            ));
        }
        if meta.mode & 0o020 != 0 && !sticky {
            group = true;
        }
        match ancestor.parent() {
            Some(parent) if parent != ancestor => ancestor = parent,
            _ => break,
        }
    }
    let real = match file::canonicalize(context, &path) {
        Ok(p) => p,
        Err(e) if interrupted(e) => return Err(e),
        Err(e) => {
            return Ok(fail(
                root,
                format!("場所を確かめられません（{}）", code(e)),
                group,
            ));
        }
    };
    if real != path {
        return Ok(fail(
            root,
            "途中にリンクがあり、リポジトリの外を指しています",
            group,
        ));
    }
    let bytes = match file.read(context) {
        Ok(bytes) => bytes,
        Err(e) if interrupted(e) => return Err(e),
        Err(e) if e.kind == Kind::TooLarge => return Ok(fail(root, size_problem(), group)),
        Err(e) => return Ok(fail(root, format!("読めません（{}）", code(e)), group)),
    };
    Ok(project(root, decode(&bytes, Scope::Project), group))
}
