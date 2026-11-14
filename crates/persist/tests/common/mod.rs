#![allow(dead_code)]
use sodashitsu_persist::{
    Result,
    operation::{Context, OperationPool, Outcome},
};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
static NEXT: AtomicU64 = AtomicU64::new(0);
pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new() -> Self {
        use std::os::unix::fs::DirBuilderExt;
        let root = std::env::temp_dir().join(format!(
            "soda-persist-test-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        Self(root)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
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
