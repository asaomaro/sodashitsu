use crate::{Error, Result};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Value, json};
use sodashitsu_extension_host::registration::{Allow, Entry, MainView, Scope, Unresponsive, View};
use sodashitsu_protocol::json::{self as strict, Limits};
use std::{collections::BTreeSet, fmt, path::Path};

pub const MANIFEST_BYTES: usize = 64 * 1024;
pub(crate) const MANIFEST_NAME: &str = "soda-plugin.json";
pub(crate) fn limits() -> Limits {
    Limits {
        input_bytes: MANIFEST_BYTES,
        output_bytes: MANIFEST_BYTES,
        max_depth: 12,
        max_nodes: 8192,
    }
}
pub(crate) fn json_error(error: strict::Error) -> Error {
    match error {
        strict::Error::InputLimit
        | strict::Error::OutputLimit
        | strict::Error::DepthLimit
        | strict::Error::NodeLimit
        | strict::Error::Allocation => Error::Limit,
        _ => Error::Json,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NativeOs {
    Linux,
    Macos,
    Windows,
}
impl NativeOs {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Macos => "macos",
            Self::Windows => "windows",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NativeArch {
    X86_64,
    Aarch64,
}
impl NativeArch {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::X86_64 => "x86_64",
            Self::Aarch64 => "aarch64",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeTarget {
    pub os: NativeOs,
    pub arch: NativeArch,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileData {
    path: String,
    executable: bool,
}
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct FileSpec(FileData);
impl FileSpec {
    pub fn path(&self) -> &str {
        &self.0.path
    }
    pub fn executable(&self) -> bool {
        self.0.executable
    }
}
impl fmt::Debug for FileSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileSpec")
            .field("path_bytes", &self.0.path.len())
            .field("executable", &self.0.executable)
            .finish()
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Execution {
    Native {
        entry: String,
        #[serde(default)]
        args: Vec<String>,
        target: NativeTarget,
    },
    Javascript {
        entry: String,
        #[serde(default)]
        args: Vec<String>,
    },
}
impl Execution {
    fn entry(&self) -> &str {
        match self {
            Self::Native { entry, .. } | Self::Javascript { entry, .. } => entry,
        }
    }
    fn args(&self) -> &[String] {
        match self {
            Self::Native { args, .. } | Self::Javascript { args, .. } => args,
        }
    }
    fn target(&self) -> Option<NativeTarget> {
        match self {
            Self::Native { target, .. } => Some(*target),
            Self::Javascript { .. } => None,
        }
    }
    fn kind(&self) -> &'static str {
        match self {
            Self::Native { .. } => "native",
            Self::Javascript { .. } => "javascript",
        }
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    schema_version: u32,
    id: String,
    version: String,
    name: String,
    description: String,
    execution: Execution,
    files: Vec<FileData>,
    #[serde(default)]
    allow: Vec<Allow>,
    #[serde(default)]
    main_view: Option<MainView>,
    #[serde(default)]
    views: Vec<View>,
    #[serde(default)]
    on_unresponsive: Unresponsive,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Manifest {
    data: Data,
    files: Vec<FileSpec>,
}
fn text(value: &str, min: usize, max: usize) -> Result<()> {
    if value.len() > max * 4 || value.chars().count() > max {
        return Err(Error::Limit);
    }
    if value.chars().count() < min || value.chars().any(char::is_control) {
        return Err(Error::Value);
    }
    Ok(())
}
pub(crate) fn path(value: &str) -> Result<()> {
    if value.is_empty() || value.len() > 200 {
        return Err(Error::Path);
    }
    if value
        .bytes()
        .any(|b| !b.is_ascii_alphanumeric() && !b"_-/.".contains(&b))
    {
        return Err(Error::Path);
    }
    let mut count = 0;
    for segment in value.split('/') {
        count += 1;
        if segment.is_empty()
            || segment.len() > 64
            || matches!(segment, "." | "..")
            || segment.ends_with('.')
        {
            return Err(Error::Path);
        }
        let name = segment.split('.').next().unwrap().to_ascii_lowercase();
        if ["con", "prn", "aux", "nul"].contains(&name.as_str())
            || (name.len() == 4
                && (name.starts_with("com") || name.starts_with("lpt"))
                && matches!(name.as_bytes()[3], b'1'..=b'9'))
        {
            return Err(Error::Path);
        }
    }
    if count > 8 {
        return Err(Error::Path);
    }
    Ok(())
}
fn version(value: &str) -> bool {
    let parts: Vec<_> = value.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.len() <= 10
                && (part.len() == 1 || !part.starts_with('0'))
                && part.bytes().all(|b| b.is_ascii_digit())
                && part.parse::<u32>().is_ok()
        })
}
impl Manifest {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(strict::parse(bytes, limits()).map_err(json_error)?)
    }
    pub(crate) fn from_value(value: Value) -> Result<Self> {
        strict::encode(&value, limits()).map_err(json_error)?;
        let data: Data = serde_json::from_value(value).map_err(|_| Error::Shape)?;
        if data.schema_version != 1 {
            return Err(Error::Version);
        }
        if !version(&data.version) {
            return Err(Error::Value);
        }
        text(&data.name, 1, 80)?;
        text(&data.description, 0, 200)?;
        if data.files.is_empty() || data.files.len() > 128 {
            return Err(Error::Limit);
        }
        let mut names = BTreeSet::new();
        for file in &data.files {
            path(&file.path)?;
            let folded = file.path.to_ascii_lowercase();
            if folded == MANIFEST_NAME || !names.insert(folded) {
                return Err(Error::Path);
            }
        }
        for name in &names {
            for (index, _) in name.match_indices('/') {
                if names.contains(&name[..index]) {
                    return Err(Error::Path);
                }
            }
        }
        path(data.execution.entry())?;
        let entry = data
            .files
            .iter()
            .find(|file| file.path == data.execution.entry())
            .ok_or(Error::Path)?;
        if data.execution.target().is_some() && !entry.executable {
            return Err(Error::Value);
        }
        if data.execution.target().is_none() && !data.execution.entry().ends_with(".mjs") {
            return Err(Error::Value);
        }
        let files = data.files.iter().cloned().map(FileSpec).collect();
        let manifest = Self { data, files };
        let target = manifest.target().unwrap_or(NativeTarget {
            os: NativeOs::Linux,
            arch: NativeArch::X86_64,
        });
        manifest.bind(
            Path::new(if cfg!(windows) {
                r"C:\package"
            } else {
                "/package"
            }),
            Scope::User,
            target.os.as_str(),
            target.arch.as_str(),
        )?;
        strict::encode(&manifest.as_value(), limits()).map_err(json_error)?;
        Ok(manifest)
    }
    pub fn id(&self) -> &str {
        &self.data.id
    }
    pub fn version(&self) -> &str {
        &self.data.version
    }
    pub fn name(&self) -> &str {
        &self.data.name
    }
    pub fn entry(&self) -> &str {
        self.data.execution.entry()
    }
    pub fn kind(&self) -> &'static str {
        self.data.execution.kind()
    }
    pub fn target(&self) -> Option<NativeTarget> {
        self.data.execution.target()
    }
    pub fn files(&self) -> &[FileSpec] {
        &self.files
    }
    pub fn as_value(&self) -> Value {
        serde_json::to_value(&self.data).expect("manifest serialization")
    }
    pub fn bind(&self, root: &Path, scope: Scope, os: &str, arch: &str) -> Result<Entry> {
        if !root.is_absolute() || root.to_str().is_none() {
            return Err(Error::Path);
        }
        if let Some(target) = self.target()
            && (target.os.as_str() != os || target.arch.as_str() != arch)
        {
            return Err(Error::UnsupportedTarget);
        }
        let joined = root.join(self.entry());
        let execution = if self.target().is_some() {
            json!({"kind":"native","program":joined,"args":self.data.execution.args()})
        } else {
            json!({"kind":"javascript","script":joined,"args":self.data.execution.args(),"node":null})
        };
        Entry::from_value(json!({"id":self.id(),"execution":execution,"description":self.data.description,"enabled":false,"allow":self.data.allow,"main_view":self.data.main_view,"views":self.data.views,"on_unresponsive":self.data.on_unresponsive,"cwd":null}), scope).map_err(|error| match error {
            sodashitsu_extension_host::registration::Error::Limit => Error::Limit,
            _ => Error::Value,
        })
    }
}
impl Serialize for Manifest {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        self.data.serialize(serializer)
    }
}
impl fmt::Debug for Manifest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Manifest")
            .field("kind", &self.kind())
            .field("files", &self.files.len())
            .finish_non_exhaustive()
    }
}
