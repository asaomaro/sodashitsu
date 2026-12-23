//! Server-owned command definitions; executable text never appears in replies.
use crate::runtime::{Error, Result, storage::StateFiles};
use serde::Deserialize;
use sodashitsu_protocol::custom_commands::{Catalog, CommandInfo, Dimension, Kind};
use std::{
    collections::HashSet,
    sync::{Arc, RwLock},
};
use tokio::sync::{Mutex, Semaphore, watch};
use uuid::Uuid;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    commands: Vec<Definition>,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Definition {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub command: String,
    #[serde(default, deserialize_with = "optional_nonnull")]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "optional_nonnull")]
    pub width: Option<Dimension>,
    #[serde(default, deserialize_with = "optional_nonnull")]
    pub height: Option<Dimension>,
}
fn optional_nonnull<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}
impl Definition {
    fn info(&self) -> CommandInfo {
        CommandInfo {
            id: self.id.clone(),
            kind: self.kind,
            description: self.description.clone(),
            width: self.width.clone(),
            height: self.height.clone(),
        }
    }
}
fn dimension(value: &Dimension) -> bool {
    match value {
        Dimension::Cells(value) => (1..=1000).contains(value),
        Dimension::Percent(value) => value.strip_suffix('%').is_some_and(|n| {
            !n.is_empty()
                && !n.starts_with('0')
                && n.bytes().all(|v| v.is_ascii_digit())
                && n.parse::<u16>().is_ok_and(|n| (1..=100).contains(&n))
        }),
    }
}
fn valid(def: &Definition) -> bool {
    let mut chars = def.id.bytes();
    let valid_id = def.id.len() <= 64
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-');
    let command_units = def.command.encode_utf16().count();
    valid_id
        && command_units > 0
        && command_units <= 4096
        && !def.command.trim().is_empty()
        && !def
            .command
            .chars()
            .any(|c| (c <= '\u{1f}' && c != '\n') || c == '\u{7f}')
        && def.description.as_ref().is_none_or(|text| {
            !text.is_empty()
                && text.encode_utf16().count() <= 200
                && !text.chars().any(|c| c <= '\u{1f}' || c == '\u{7f}')
        })
        && (def.kind == Kind::Popup || def.width.is_none() && def.height.is_none())
        && def.width.as_ref().is_none_or(dimension)
        && def.height.as_ref().is_none_or(dimension)
}
fn parse(bytes: &[u8]) -> std::result::Result<Vec<Definition>, ()> {
    let value: File = serde_json::from_slice(bytes).map_err(|_| ())?;
    if value.commands.len() > 100 {
        return Err(());
    }
    let mut seen = HashSet::new();
    if value
        .commands
        .iter()
        .any(|def| !valid(def) || !seen.insert(&def.id))
    {
        return Err(());
    }
    Ok(value.commands)
}
struct Current {
    public: Catalog,
    definitions: Vec<Definition>,
}
pub(super) struct Service {
    files: Arc<StateFiles>,
    state: RwLock<Current>,
    serial: Mutex<()>,
    changed: watch::Sender<Catalog>,
    shell_slots: Arc<Semaphore>,
}
impl Service {
    pub async fn load(files: Arc<StateFiles>) -> Result<Arc<Self>> {
        let initial = Catalog {
            revision: Uuid::new_v4(),
            commands: vec![],
            problem: None,
            warning: None,
        };
        let service = Arc::new(Self {
            files,
            state: RwLock::new(Current {
                public: initial.clone(),
                definitions: vec![],
            }),
            serial: Mutex::new(()),
            changed: watch::channel(initial).0,
            shell_slots: Arc::new(Semaphore::new(16)),
        });
        service.read_replace().await?;
        Ok(service)
    }
    async fn read_replace(&self) -> Result<Catalog> {
        let _serial = self.serial.lock().await;
        let (bytes, warning, problem) = self.files.load_custom_commands().await?;
        let parsed = bytes.as_deref().map(parse).transpose();
        let (definitions, problem) = match parsed {
            Ok(definitions) => (definitions.unwrap_or_default(), problem),
            Err(()) => (vec![], Some("commands.json: 内容が規則に合いません".into())),
        };
        let public = Catalog {
            revision: Uuid::new_v4(),
            commands: definitions.iter().map(Definition::info).collect(),
            problem,
            warning,
        };
        *self.state.write().map_err(|_| Error::Internal)? = Current {
            public: public.clone(),
            definitions,
        };
        self.changed.send_replace(public.clone());
        Ok(public)
    }
    pub async fn reload(self: &Arc<Self>) -> Result<Catalog> {
        let service = self.clone();
        tokio::spawn(async move { service.read_replace().await })
            .await
            .map_err(|_| Error::Internal)?
    }
    #[cfg(target_os = "linux")]
    pub async fn shell(
        self: &Arc<Self>,
        definition: Definition,
        revision: Uuid,
        cwd: std::path::PathBuf,
        environment: std::collections::BTreeMap<std::ffi::OsString, std::ffi::OsString>,
        grant: crate::runtime::lifecycle::ConnectionGrant,
        source: Option<crate::runtime::panes::BindingRun>,
    ) -> Result<()> {
        #[cfg(unix)]
        use std::os::unix::process::CommandExt;
        #[cfg(windows)]
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        let permit = self
            .shell_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let service = self.clone();
        let (send, receive) = tokio::sync::oneshot::channel();
        std::thread::Builder::new()
            .name("soda-command-reaper".into())
            .spawn(move || {
                let _permit = permit;
                let Ok(state) = service.state.read() else {
                    let _ = send.send(Err(Error::Internal));
                    return;
                };
                if state.public.revision != revision
                    || !state
                        .definitions
                        .iter()
                        .any(|value| value.id == definition.id)
                    || !grant.normal_session()
                    || source.as_ref().is_some_and(|source| !source.is_current())
                {
                    let _ = send.send(Err(Error::Conflict));
                    return;
                }
                #[cfg(unix)]
                let mut command = {
                    let mut command = Command::new("/bin/sh");
                    command.args(["-lc", &definition.command]);
                    command
                };
                #[cfg(windows)]
                let mut command = {
                    let mut command = Command::new("powershell.exe");
                    command.args(["-NoProfile", "-Command", &definition.command]);
                    command.creation_flags(0x0000_0200 | 0x0800_0000);
                    command
                };
                command
                    .current_dir(cwd)
                    .env_clear()
                    .envs(environment)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                // SAFETY: the child executes only the async-signal-safe setsid syscall
                // before exec; no allocation, locks or shared runtime state are touched.
                #[cfg(unix)]
                unsafe {
                    command.pre_exec(|| {
                        rustix::process::setsid()
                            .map(|_| ())
                            .map_err(std::io::Error::from)
                    });
                }
                let spawned = command.spawn();
                drop(state);
                match spawned {
                    Ok(mut child) => {
                        let _ = send.send(Ok(()));
                        let _ = child.wait();
                    }
                    Err(_) => {
                        let _ = send.send(Err(Error::SpawnFailed));
                    }
                }
            })
            .map_err(|_| Error::Unavailable)?;
        receive.await.map_err(|_| Error::OutcomeUnknown)?
    }
    pub async fn admission(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.serial.lock().await
    }
    pub fn catalog(&self) -> Result<Catalog> {
        Ok(self
            .state
            .read()
            .map_err(|_| Error::Internal)?
            .public
            .clone())
    }
    pub fn subscribe(&self) -> watch::Receiver<Catalog> {
        self.changed.subscribe()
    }
    pub fn resolve(&self, revision: Uuid, id: &str) -> Result<Definition> {
        let state = self.state.read().map_err(|_| Error::Internal)?;
        if state.public.revision != revision {
            return Err(Error::Conflict);
        }
        state
            .definitions
            .iter()
            .find(|def| def.id == id)
            .cloned()
            .ok_or(Error::Conflict)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_null_control_and_more_than_one_hundred_commands() {
        for input in [
            r#"{"commands":[{"id":"a","type":"shell","command":"x","description":null}]}"#,
            r#"{"commands":[{"id":"a","type":"shell","command":"x\tbad"}]}"#,
        ] {
            assert!(parse(input.as_bytes()).is_err());
        }
        let commands = (0..101)
            .map(|i| serde_json::json!({"id":format!("c{i}"),"type":"shell","command":"true"}))
            .collect::<Vec<_>>();
        assert!(
            parse(
                serde_json::to_string(&serde_json::json!({"commands":commands}))
                    .unwrap()
                    .as_bytes()
            )
            .is_err()
        );
    }
    #[test]
    fn strict_config_is_atomic_bounded_and_never_serializes_executable() {
        let parsed=parse(br#"{"commands":[{"id":"hello","type":"shell","command":"echo secret","description":"test"}]}"#).unwrap();
        assert!(
            !serde_json::to_string(&parsed[0].info())
                .unwrap()
                .contains("secret")
        );
        for value in [
            r#"{"commands":[{"id":"BAD","type":"shell","command":"x"}]}"#,
            r#"{"commands":[{"id":"a","type":"pane","command":"x","width":4}]}"#,
            r#"{"commands":[{"id":"a","type":"popup","command":"x","height":"01%"}]}"#,
            r#"{"commands":[{"id":"a","type":"shell","command":"x"},{"id":"a","type":"shell","command":"x"}]}"#,
        ] {
            assert!(parse(value.as_bytes()).is_err());
        }
    }
}
