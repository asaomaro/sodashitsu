#![cfg(all(target_os = "linux", feature = "runtime"))]

use sodashitsu_server::runtime::voice::{Profile, Worker};
use std::{
    env,
    path::{Path, PathBuf},
};

#[tokio::test]
#[ignore = "requires a configured local VOICEVOX CORE installation"]
async fn synthesizes_twice_on_the_same_real_python_worker() {
    let install = PathBuf::from(env::var_os("SODA_TEST_VOICE_HOME").unwrap());
    let python = env::var_os("SODA_TEST_VOICE_PYTHON")
        .map_or_else(|| "/usr/bin/python3".into(), PathBuf::from);
    let data = tempfile::tempdir().unwrap();
    let mut worker = Worker::start(&Profile {
        python,
        python_path: Some(install.join("python")),
        assets_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/voice-core"),
        runtime_dir: install.join("runtime"),
        data_dir: data.path().into(),
        version: "0.17.1".into(),
    })
    .await
    .unwrap();
    let pid = worker.pid();
    let greeting = worker.synthesize(8, "こんにちは。").await.unwrap();
    let next = worker.synthesize(8, "別の文章です。").await.unwrap();
    assert_eq!(worker.pid(), pid);
    assert_ne!(greeting, next);
    for wav in [greeting, next] {
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert!(wav.len() > 8192);
        assert!(wav[512..].iter().any(|&byte| byte != 0));
    }
    worker.shutdown().await.unwrap();
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
}
