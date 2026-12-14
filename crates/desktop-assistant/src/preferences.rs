//! Current local desktop preferences, with no credentials.
use crate::portrait_catalog::Character;
use serde::{Deserialize, Serialize};
use sodashitsu_management_client::loopback::Loopback;
use sodashitsu_persist::{
    self as persist, Kind, Stage, TargetEffect,
    atomic::{CommitMode, PreparedWrite},
    file::{BoundedFile, ParentDir, ReadPolicy},
    lock::{LockLease, LockOptions},
    operation::{Context, Operation, OperationPool, Outcome},
};
use std::{
    env,
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

const FILE: &str = "desktop.json";
const DEVICE_FILE: &str = "desktop-device.json";
const SCHEMA: u8 = 1;
const LIMIT: usize = 16 * 1024;
const IO_TIME: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Location,
    InvalidDocument,
    Conflict,
    Unavailable,
    OutcomeUnknown,
}

impl From<persist::Error> for Error {
    fn from(error: persist::Error) -> Self {
        if error.effect == TargetEffect::Unknown {
            return Self::OutcomeUnknown;
        }
        match (error.kind, error.stage) {
            (Kind::InvalidLimit | Kind::TooLarge, Stage::Read) => Self::InvalidDocument,
            (Kind::ConditionChanged, Stage::Commit) => Self::Conflict,
            _ => Self::Unavailable,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Saved {
    pub cleanup_incomplete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PortraitPreferences {
    pub character: Character,
    pub size: i32,
    pub reduced_motion: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_material: Option<String>,
}

impl Default for PortraitPreferences {
    fn default() -> Self {
        Self {
            character: Character::default(),
            size: 192,
            reduced_motion: false,
            custom_material: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VoicePreferences {
    pub profile: Option<String>,
    pub speaker: Option<i32>,
    pub enabled: bool,
    pub muted: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesktopTheme {
    #[default]
    System,
    Light,
    Dark,
}

impl DesktopTheme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowLayer {
    #[default]
    Normal,
    AlwaysOnTop,
}

impl WindowLayer {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::AlwaysOnTop => "always_on_top",
        }
    }
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "normal" => Some(Self::Normal),
            "always_on_top" => Some(Self::AlwaysOnTop),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppearancePreferences {
    pub theme: DesktopTheme,
    pub window_layer: WindowLayer,
    pub tray_enabled: bool,
}

#[derive(Clone, Default)]
pub struct Preferences {
    pub server_origin: Option<Loopback>,
    pub portrait: PortraitPreferences,
    pub voice: VoicePreferences,
    pub appearance: AppearancePreferences,
}

impl PartialEq for Preferences {
    fn eq(&self, other: &Self) -> bool {
        self.server_origin.map(Loopback::address) == other.server_origin.map(Loopback::address)
            && self.portrait == other.portrait
            && self.voice == other.voice
            && self.appearance == other.appearance
    }
}
impl Eq for Preferences {}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: u8,
    #[serde(default)]
    server_origin: Option<String>,
    #[serde(default)]
    portrait: PortraitPreferences,
    #[serde(default)]
    voice: VoicePreferences,
    #[serde(default)]
    appearance: AppearancePreferences,
}

impl Document {
    fn decode(bytes: &[u8]) -> persist::Result<Preferences> {
        let invalid = || persist::Error::new(Kind::InvalidLimit, Stage::Read);
        let document: Self = serde_json::from_slice(bytes).map_err(|_| invalid())?;
        if document.schema != SCHEMA {
            return Err(invalid());
        }
        let server_origin = document
            .server_origin
            .as_deref()
            .map(Loopback::parse)
            .transpose()
            .map_err(|_| invalid())?;
        let preferences = Preferences {
            server_origin,
            portrait: document.portrait,
            voice: document.voice,
            appearance: document.appearance,
        };
        preferences.validate().map_err(|_| invalid())?;
        Ok(preferences)
    }

    fn encode(preferences: &Preferences) -> persist::Result<Vec<u8>> {
        preferences
            .validate()
            .map_err(|_| persist::Error::new(Kind::InvalidLimit, Stage::Prepare))?;
        let mut bytes = serde_json::to_vec(&Self {
            schema: SCHEMA,
            server_origin: preferences.server_origin.map(origin),
            portrait: preferences.portrait.clone(),
            voice: preferences.voice.clone(),
            appearance: preferences.appearance.clone(),
        })
        .map_err(|_| persist::Error::new(Kind::InvalidLimit, Stage::Prepare))?;
        bytes.push(b'\n');
        if bytes.len() > LIMIT {
            return Err(persist::Error::new(Kind::InvalidLimit, Stage::Prepare));
        }
        Ok(bytes)
    }
}

impl Preferences {
    fn validate(&self) -> Result<(), ()> {
        if !(64..=512).contains(&self.portrait.size) {
            return Err(());
        }
        if let Some(material) = &self.portrait.custom_material {
            if !crate::materials::is_valid_material_id(material) {
                return Err(());
            }
        }
        if let Some(path) = &self.voice.profile {
            if path.len() > 4096 || path.contains('\0') || !Path::new(path).is_absolute() {
                return Err(());
            }
        }
        if self.voice.speaker.is_some_and(|speaker| speaker < 0)
            || (self.voice.speaker.is_some() && self.voice.profile.is_none())
        {
            return Err(());
        }
        Ok(())
    }
}

pub fn origin(endpoint: Loopback) -> String {
    format!("http://{}", endpoint.address())
}

pub struct Store {
    root: PathBuf,
    pool: OperationPool,
}

impl Store {
    pub fn for_current_user() -> Result<Self, Error> {
        let config = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
                    .map(|path| path.join(".config"))
            })
            .ok_or(Error::Location)?;
        Ok(Self {
            root: config.join("sodashitsu"),
            pool: OperationPool::new(),
        })
    }

    pub async fn load(&self) -> Result<Option<Preferences>, Error> {
        let root = self.root.clone();
        settled(self.pool.start(IO_TIME, move |context| {
            let Some(parent) = absent(ParentDir::open(context, &root))? else {
                return Ok(None);
            };
            load(context, &parent)
        })?)
        .await
        .map_err(Error::from)
    }

    /// The installation identifier is a routing namespace, not a credential.
    pub async fn device_id(&self) -> Result<uuid::Uuid, Error> {
        let root = self.root.clone();
        settled(self.pool.start(IO_TIME, move |context| {
            let parent = ParentDir::create_private(context, &root)?;
            let name = Path::new(DEVICE_FILE);
            let lease = LockLease::acquire(context, &parent, name, LockOptions::default())?;
            let result = (|| {
                if let Some(id) = load_device(context, &parent)? {
                    return Ok(id);
                }
                let id = sodashitsu_domain::new_id()
                    .map_err(|_| persist::Error::new(Kind::InvalidLimit, Stage::Prepare))?;
                let bytes = serde_json::to_vec(&DeviceDocument {
                    schema: SCHEMA,
                    device_id: id.to_string(),
                })
                .map_err(|_| persist::Error::new(Kind::InvalidLimit, Stage::Prepare))?;
                let result = PreparedWrite::prepare(context, &parent, name, &bytes)?
                    .commit_with_check(context, Some(&lease), CommitMode::CreateOnly, || Ok(()));
                match result {
                    Ok(_) => {}
                    Err(error) if error.effect == TargetEffect::Replaced => {}
                    Err(error) => return Err(error),
                }
                load_device(context, &parent)?
                    .ok_or_else(|| persist::Error::new(Kind::InvalidLimit, Stage::Read))
            })();
            let released = lease.release();
            match (result, released) {
                (Ok(id), Ok(())) => Ok(id),
                (Err(error), _) | (_, Err(error)) => Err(error),
            }
        })?)
        .await
        .map_err(Error::from)
    }

    pub async fn save(
        &self,
        expected: Option<Preferences>,
        candidate: Preferences,
    ) -> Result<Saved, Error> {
        let root = self.root.clone();
        let active = self.pool.start(IO_TIME, move |context| {
            let parent = ParentDir::create_private(context, &root)?;
            let name = Path::new(FILE);
            let lease = LockLease::acquire(context, &parent, name, LockOptions::default())?;
            let bytes = Document::encode(&candidate)?;
            let report = PreparedWrite::prepare(context, &parent, name, &bytes)?
                .commit_with_final_check(
                    context,
                    Some(&lease),
                    CommitMode::Replace,
                    || Ok(()),
                    || {
                        let actual = load(context, &parent)?;
                        if actual == expected {
                            Ok(())
                        } else {
                            Err(persist::Error::new(Kind::ConditionChanged, Stage::Commit))
                        }
                    },
                );
            let release_failed = lease.release().is_err();
            let report = report?;
            Ok(Saved {
                cleanup_incomplete: release_failed || report.cleanup_incomplete,
            })
        })?;
        saved(settled(active).await)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeviceDocument {
    schema: u8,
    device_id: String,
}

fn load_device(context: &Context, parent: &ParentDir<'_>) -> persist::Result<Option<uuid::Uuid>> {
    let Some(file) = absent(BoundedFile::open_at(
        context,
        parent,
        Path::new(DEVICE_FILE),
        ReadPolicy::private(256)?,
    ))?
    else {
        return Ok(None);
    };
    let invalid = || persist::Error::new(Kind::InvalidLimit, Stage::Read);
    let document: DeviceDocument =
        serde_json::from_slice(&file.read_stable(context)?).map_err(|_| invalid())?;
    let id = uuid::Uuid::parse_str(&document.device_id).map_err(|_| invalid())?;
    if document.schema != SCHEMA || id.is_nil() || id.to_string() != document.device_id {
        return Err(invalid());
    }
    Ok(Some(id))
}

fn saved(result: persist::Result<Saved>) -> Result<Saved, Error> {
    match result {
        // The operation owner records the effect when the worker settles.
        Err(error) if error.effect == TargetEffect::Replaced => Ok(Saved {
            cleanup_incomplete: true,
        }),
        other => other.map_err(Error::from),
    }
}

async fn settled<T>(operation: Operation<T>) -> persist::Result<T> {
    let (cancel, kind) = match operation.wait().await {
        Outcome::Finished(result) => return result,
        Outcome::CommitInProgress(pending) => return pending.wait().await,
        Outcome::Cancelled(cancel) => (cancel, Kind::Cancelled),
        Outcome::TimedOut(cancel) => (cancel, Kind::TimedOut),
    };
    cancel.settled().await;
    Err(persist::Error::new(kind, Stage::Operation))
}

fn absent<T>(result: persist::Result<T>) -> persist::Result<Option<T>> {
    match result {
        Ok(item) => Ok(Some(item)),
        Err(error) if error.kind == Kind::Io(ErrorKind::NotFound) => Ok(None),
        Err(error) => Err(error),
    }
}

fn load(context: &Context, parent: &ParentDir<'_>) -> persist::Result<Option<Preferences>> {
    let policy = ReadPolicy::private(LIMIT)?;
    let Some(file) = absent(BoundedFile::open_at(
        context,
        parent,
        Path::new(FILE),
        policy,
    ))?
    else {
        return Ok(None);
    };
    Document::decode(&file.read_stable(context)?).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Fixture {
        root: PathBuf,
        store: Store,
    }

    impl Fixture {
        fn new() -> Self {
            let root = env::temp_dir().join(format!(
                "soda-settings-{}",
                sodashitsu_domain::new_id().unwrap()
            ));
            Self {
                store: Store {
                    root: root.join("app"),
                    pool: OperationPool::new(),
                },
                root,
            }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[tokio::test]
    async fn device_identity_is_stable_and_refuses_invalid_existing_data() {
        let fixture = Fixture::new();
        let first = fixture.store.device_id().await.unwrap();
        assert!(!first.is_nil());
        assert_eq!(fixture.store.device_id().await.unwrap(), first);
        let mut preferences = Preferences::default();
        preferences.portrait.size = 320;
        fixture.store.save(None, preferences).await.unwrap();
        assert_eq!(fixture.store.device_id().await.unwrap(), first);
        let path = fixture.store.root.join(DEVICE_FILE);
        let invalid = br#"{"schema":1,"device_id":"00000000-0000-0000-0000-000000000000"}"#;
        fs::write(&path, invalid).unwrap();
        assert_eq!(fixture.store.device_id().await, Err(Error::InvalidDocument));
        assert_eq!(fs::read(&path).unwrap(), invalid);
    }

    #[tokio::test]
    async fn simultaneous_device_initialization_publishes_one_identity() {
        let fixture = Fixture::new();
        let second = Store {
            root: fixture.store.root.clone(),
            pool: OperationPool::new(),
        };
        let (a, b) = tokio::join!(fixture.store.device_id(), second.device_id());
        assert_eq!(a.unwrap(), b.unwrap());
    }

    #[tokio::test]
    async fn stores_the_canonical_endpoint_and_rejects_an_outdated_writer() {
        let fixture = Fixture::new();
        let store = &fixture.store;
        assert!(store.load().await.unwrap().is_none());
        let first = Loopback::parse("http://[::1]:4000/").unwrap();
        let other = Loopback::parse("http://127.0.0.1:4001").unwrap();
        let initial = Preferences {
            server_origin: Some(first),
            ..Preferences::default()
        };
        assert!(
            !store
                .save(None, initial.clone())
                .await
                .unwrap()
                .cleanup_incomplete
        );
        assert_eq!(
            origin(store.load().await.unwrap().unwrap().server_origin.unwrap()),
            "http://[::1]:4000"
        );
        let mut updated = initial.clone();
        updated.portrait.size = 300;
        updated.voice.profile = Some("/tmp/voice.json".into());
        updated.voice.speaker = Some(7);
        store
            .save(Some(initial.clone()), updated.clone())
            .await
            .unwrap();
        assert_eq!(
            store.save(Some(initial), updated.clone()).await,
            Err(Error::Conflict)
        );
        assert_eq!(
            store
                .load()
                .await
                .unwrap()
                .unwrap()
                .server_origin
                .unwrap()
                .address(),
            first.address()
        );
        let mut candidate = updated.clone();
        candidate.server_origin = Some(other);
        store.save(Some(updated.clone()), candidate).await.unwrap();
        let loaded = store.load().await.unwrap().unwrap();
        assert_eq!(loaded.portrait, updated.portrait);
        assert_eq!(loaded.voice, updated.voice);
    }

    #[tokio::test]
    async fn refuses_invalid_current_documents_without_replacing_them() {
        let fixture = Fixture::new();
        let store = &fixture.store;
        let valid = Loopback::parse("http://127.0.0.1:4000").unwrap();
        let valid = Preferences {
            server_origin: Some(valid),
            ..Preferences::default()
        };
        store.save(None, valid.clone()).await.unwrap();
        let path = store.root.join(FILE);
        let cases = [
            br#"{"schema":2,"server_origin":"http://127.0.0.1:4000"}"#.as_slice(),
            br#"{"schema":1,"server_origin":"http://127.0.0.1:4000","token":"not-stored"}"#,
            br#"{"schema":1,"server_origin":"http://192.0.2.1:4000"}"#,
            br#"{"schema":1,"portrait":{"size":63}}"#,
            br#"{"schema":1,"portrait":{"character":"unknown"}}"#,
            br#"{"schema":1,"portrait":{"custom_material":"../escape"}}"#,
            br#"{"schema":1,"portrait":{"custom_material":"UPPER"}}"#,
            br#"{"schema":1,"portrait":{"custom_material":""}}"#,
            br#"{"schema":1,"voice":{"speaker":1}}"#,
            br#"{"schema":1,"voice":{"profile":"relative"}}"#,
            br#"{"schema":1,"voice":{"unknown":true}}"#,
        ];
        for bytes in cases {
            fs::write(&path, bytes).unwrap();
            assert_eq!(store.load().await.err(), Some(Error::InvalidDocument));
            assert_eq!(
                store.save(Some(valid.clone()), valid.clone()).await,
                Err(Error::InvalidDocument)
            );
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }

    #[tokio::test]
    async fn reports_a_real_committed_write_even_if_staging_cleanup_fails() {
        let fixture = Fixture::new();
        let root = fixture.store.root.clone();
        let endpoint = Loopback::parse("http://127.0.0.1:4002").unwrap();
        let preferences = Preferences {
            server_origin: Some(endpoint),
            ..Preferences::default()
        };
        let bytes = Document::encode(&preferences).unwrap();
        let target = root.join(FILE);
        let outcome = fixture
            .store
            .pool
            .start(IO_TIME, move |context| {
                let parent = ParentDir::create_private(context, &root)?;
                let name = Path::new(FILE);
                let lease = LockLease::acquire(context, &parent, name, LockOptions::default())?;
                let prepared = PreparedWrite::prepare(context, &parent, name, &bytes)?;
                let staging = fs::read_dir(&root)
                    .unwrap()
                    .map(|entry| entry.unwrap().path())
                    .find(|path| path.is_dir())
                    .expect("private staging directory");
                let report = prepared.commit_with_final_check(
                    context,
                    Some(&lease),
                    CommitMode::Replace,
                    || Ok(()),
                    || {
                        fs::write(staging.join("fixture-blocks-cleanup"), b"fixture").unwrap();
                        Ok(())
                    },
                );
                let release_failed = lease.release().is_err();
                let report = report?;
                Ok(Saved {
                    cleanup_incomplete: release_failed || report.cleanup_incomplete,
                })
            })
            .unwrap();
        let result = settled(outcome).await;
        assert_eq!(result.as_ref().unwrap_err().effect, TargetEffect::Replaced);
        assert!(saved(result).unwrap().cleanup_incomplete);
        assert_eq!(
            fs::read(target).unwrap(),
            Document::encode(&preferences).unwrap()
        );
    }

    #[test]
    fn optional_fields_and_url_free_document_use_normal_defaults() {
        let url =
            Document::decode(br#"{"schema":1,"server_origin":"http://127.0.0.1:4000/"}"#).unwrap();
        assert_eq!(origin(url.server_origin.unwrap()), "http://127.0.0.1:4000");
        assert_eq!(url.portrait, PortraitPreferences::default());
        let mut offline = Preferences::default();
        offline.portrait.size = 512;
        offline.portrait.custom_material = Some("mat-01_abc".to_owned());
        let decoded = Document::decode(&Document::encode(&offline).unwrap()).unwrap();
        assert!(decoded.server_origin.is_none());
        assert_eq!(decoded.portrait.size, 512);
        assert_eq!(
            decoded.portrait.custom_material.as_deref(),
            Some("mat-01_abc")
        );
        offline.voice.profile = Some(format!("/{}", "x".repeat(4096)));
        assert!(Document::encode(&offline).is_err());
        offline.voice.profile = Some(format!("/{}", "\"".repeat(4095)));
        assert!(Document::encode(&offline).is_ok());
        offline.voice.profile = Some(format!("/{}", "\u{0001}".repeat(4095)));
        assert!(Document::encode(&offline).is_err());
    }

    #[tokio::test]
    async fn timed_out_settings_wait_for_the_owned_worker_to_finish() {
        let pool = OperationPool::new();
        let (entered, started) = tokio::sync::oneshot::channel();
        let (release, proceed) = std::sync::mpsc::channel();
        let operation = pool
            .start(Duration::from_secs(1), move |context| {
                entered.send(()).unwrap();
                proceed.recv().unwrap();
                context.ensure_live()
            })
            .unwrap();
        let monitor = operation.cancellation();
        let mut result = tokio::spawn(settled(operation));
        started.await.unwrap();
        let early = tokio::time::timeout(Duration::from_millis(1200), &mut result).await;
        release.send(()).unwrap();
        assert!(
            early.is_err(),
            "the settings exited while its I/O worker was still in flight"
        );
        assert_eq!(result.await.unwrap().unwrap_err().kind, Kind::TimedOut);
        assert_eq!(monitor.settled().await.effect, TargetEffect::None);
    }

    #[test]
    fn appearance_preferences_roundtrip_defaults_and_rejects_invalid_values() {
        let missing_appearance = br#"{"schema":1}"#;
        let decoded = Document::decode(missing_appearance).unwrap();
        assert_eq!(decoded.appearance, AppearancePreferences::default());

        let mut prefs = Preferences::default();
        prefs.appearance = AppearancePreferences {
            theme: DesktopTheme::Dark,
            window_layer: WindowLayer::AlwaysOnTop,
            tray_enabled: true,
        };
        let encoded = Document::encode(&prefs).unwrap();
        let reloaded = Document::decode(&encoded).unwrap();
        assert_eq!(reloaded.appearance, prefs.appearance);

        let bad_theme = br#"{"schema":1,"appearance":{"theme":"neon"}}"#;
        assert!(Document::decode(bad_theme).is_err());

        let bad_layer = br#"{"schema":1,"appearance":{"window_layer":"floating"}}"#;
        assert!(Document::decode(bad_layer).is_err());

        let unknown_field = br#"{"schema":1,"appearance":{"extra":true}}"#;
        assert!(Document::decode(unknown_field).is_err());
    }
}
