use sodashitsu_pty::{Pty,SpawnSpec,Limits,Geometry};
#[tokio::main(flavor="multi_thread",worker_threads=2)]
async fn main() {
 let mut pty=tokio::task::spawn_blocking(|| Pty::spawn(SpawnSpec {
  program:"/bin/sh".into(),args:vec!["-c".into(),"printf owned-spawn".into()],cwd:"/tmp".into(),env:Default::default(),geometry:Geometry::default(),
 }, Limits::default())).await.unwrap().unwrap();
 let mut observer=pty.exit_observer();let mut bytes=Vec::new();
 tokio::time::timeout(std::time::Duration::from_secs(4),async {
  while let Some(chunk)=pty.read().await {bytes.extend(chunk);}
  let report=observer.wait().await.unwrap();assert_eq!(report.code,Some(0));assert!(report.leader_reaped&&report.io_drained&&!report.timed_out);
 }).await.unwrap();
 assert_eq!(bytes,b"owned-spawn");println!("blocking-started native PTY keeps Tokio context, Send ownership, output and complete exit");
}
