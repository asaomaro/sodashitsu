use super::*;
use std::{fs, path::Path};

#[tokio::test]
async fn a_request_deadline_reaps_the_owned_python_group() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(
        dir.join("resident.py"),
        r#"import json, os, pathlib, subprocess, sys, time
config = json.loads(sys.stdin.readline())
inference = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'],
    stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
pathlib.Path(config['dataDir'], 'pids').write_text(f'{os.getpid()} {inference.pid}')
print(json.dumps({'ready':True,'version':config['version'],'gpu':False}), flush=True)
packet = json.loads(sys.stdin.readline())
pathlib.Path(config['dataDir'], 'received').write_text(packet['id'])
time.sleep(60)
"#,
    )
    .unwrap();
    let mut worker = Worker::start(&Profile {
        python: "/usr/bin/python3".into(),
        python_path: None,
        assets_dir: dir.into(),
        runtime_dir: dir.into(),
        data_dir: dir.into(),
        version: "0.17.1".into(),
    })
    .await
    .unwrap();
    let pids = fs::read_to_string(dir.join("pids")).unwrap();
    let mut pids = pids.split_ascii_whitespace();
    let parent = pids.next().unwrap().parse::<u32>().unwrap();
    let inference = pids.next().unwrap().parse::<u32>().unwrap();
    assert_eq!(worker.pid(), parent);
    assert!(is_alive(parent) && is_alive(inference));
    let deadline = Instant::now() + Duration::from_millis(300);
    assert_eq!(
        worker.synthesize_until(8, "test deadline", deadline).await,
        Err(Error::Timeout)
    );
    assert!(dir.join("received").exists());
    assert!(!Path::new(&format!("/proc/{parent}")).exists());
    assert!(!is_alive(inference));
    assert_eq!(
        worker.synthesize(8, "next request").await,
        Err(Error::Closed)
    );
}

fn is_alive(pid: u32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|text| {
            text.rsplit_once(')')
                .and_then(|(_, state)| state.trim_start().chars().next())
        })
        .is_some_and(|state| !matches!(state, 'Z' | 'X' | 'x'))
}
