#![allow(dead_code)]
use sodashitsu_persist::{
    Result,
    operation::{Context, OperationPool, Outcome},
};
use std::{
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
static NEXT: AtomicU64 = AtomicU64::new(0);
pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-store-test-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
pub fn mode(path: impl AsRef<std::path::Path>, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}
pub fn directory(path: impl AsRef<std::path::Path>) {
    std::fs::create_dir_all(&path).unwrap();
    mode(path, 0o700);
}
pub async fn run<T: Send + 'static>(
    f: impl FnOnce(&Context) -> Result<T> + Send + 'static,
) -> Result<T> {
    match OperationPool::new()
        .start(Duration::from_secs(10), f)
        .unwrap()
        .wait()
        .await
    {
        Outcome::Finished(result) => result,
        other => panic!("unexpected {other:?}"),
    }
}
pub async fn finish<T>(op: Result<sodashitsu_persist::operation::Operation<T>>) -> Result<T> {
    match op.unwrap().wait().await {
        Outcome::Finished(r) => r,
        other => panic!("unexpected {other:?}"),
    }
}
pub async fn written(
    op: sodashitsu_extension_host::store::StoreResult<
        sodashitsu_extension_host::store::WriteOperation,
    >,
) -> sodashitsu_extension_host::store::StoreResult<sodashitsu_extension_host::store::WriteReport> {
    use sodashitsu_extension_host::store::WriteOutcome;
    match op?.wait().await {
        WriteOutcome::Finished(result) => result,
        WriteOutcome::CommitInProgress(pending) => pending.wait().await,
        other => panic!("unexpected {other:?}"),
    }
}
pub fn text(value: &serde_json::Value) -> sodashitsu_protocol::raw_json::Utf16String {
    use sodashitsu_protocol::raw_json::{Utf16String, parse_raw};
    if let Some(value) = value.as_str() {
        return Utf16String::from(value);
    }
    let raw = format!(
        "\"{}\"",
        value["$utf16"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| format!("\\u{:04x}", u.as_u64().unwrap()))
            .collect::<String>()
    );
    parse_raw(&raw).unwrap().string_utf16(4096).unwrap()
}
