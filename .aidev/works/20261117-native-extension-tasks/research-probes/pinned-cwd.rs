use std::{collections::BTreeMap,fs::{self,File},os::{fd::AsRawFd,unix::{fs::{MetadataExt,symlink}}},path::PathBuf};
use sodashitsu_pty::{Pty,SpawnSpec,Limits,Geometry};
#[tokio::main]
async fn main() {
 let base=PathBuf::from(std::env::args_os().nth(1).unwrap());
 fs::create_dir_all(base.join("project")).unwrap();
 fs::create_dir_all(base.join("other")).unwrap();
 let directory=File::open(base.join("project")).unwrap();
 let pinned=rustix::io::fcntl_dupfd_cloexec(&directory,3).unwrap();
 let metadata=directory.metadata().unwrap();
 fs::rename(base.join("project"),base.join("retired")).unwrap();
 symlink(base.join("other"),base.join("project")).unwrap();
 let code=format!("import os; s=os.stat('.'); print('cwd_identity=' + str((s.st_dev,s.st_ino)==({},{}))); print('directory_fd_closed=' + str(not os.path.exists('/proc/self/fd/{}')))",metadata.dev(),metadata.ino(),pinned.as_raw_fd());
 let cwd=PathBuf::from(format!("/proc/self/fd/{}",pinned.as_raw_fd()));
 let mut pty=tokio::task::spawn_blocking(move || {
   let _pin=pinned;
   Pty::spawn(SpawnSpec{program:"/usr/bin/python3".into(),args:vec!["-c".into(),code.into()],cwd,env:BTreeMap::new(),geometry:Geometry::default()},Limits::default()).unwrap()
 }).await.unwrap();
 let mut output=Vec::new();
 tokio::time::timeout(std::time::Duration::from_secs(5),async {
  while let Some(bytes)=pty.read().await {output.extend(bytes);}
 }).await.unwrap();
 let mut observer=pty.exit_observer();
 let report=observer.wait().await.unwrap();
 let text=String::from_utf8(output).unwrap();
 assert!(text.contains("cwd_identity=True"));
 assert!(text.contains("directory_fd_closed=True"));
 assert!(report.leader_reaped && report.io_drained && report.code==Some(0));
 println!("PASS: actual native PTY uses pinned directory after path replacement; directory FD closes on exec; child reaped and IO drained");
}
