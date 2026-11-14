use std::{collections::BTreeMap,io,os::unix::process::CommandExt,process::{Command,Stdio},time::{Duration,Instant}};
use rustix::{fs::{fcntl_getfl,fcntl_setfl,OFlags},process::{self,Pid,Signal,WaitId,WaitIdOptions},termios::{self,Winsize}};
fn main()->Result<(),Box<dyn std::error::Error>> {
 let p=rustix_openpty::openpty(None,Some(&Winsize{ws_row:3,ws_col:12,ws_xpixel:108,ws_ypixel:51}))?;
 fcntl_setfl(&p.controller,fcntl_getfl(&p.controller)?|OFlags::NONBLOCK)?;
 let code=r#"import os,tty,fcntl,termios,struct,json,signal
signal.signal(signal.SIGWINCH,lambda *_:os.write(1,b'WINCH\n'))
tty.setraw(0)
a={'tty':[os.isatty(n) for n in range(3)],'sid':os.getsid(0),'pid':os.getpid(),'pgid':os.getpgrp(),'foreground':os.tcgetpgrp(0),'env':dict(os.environ),'size':struct.unpack('HHHH',fcntl.ioctl(0,termios.TIOCGWINSZ,b'\0'*8))}
os.write(1,json.dumps(a).encode()+b'\nREADY\xff\0\n')
x=b''
while len(x)<4:x+=os.read(0,4-len(x))
os.write(1,b'ECHO'+x+b'\n')
raise SystemExit(23)
"#;
 let mut cmd=Command::new("/usr/bin/python3");cmd.arg("-c").arg(code).env_clear().env("SODA_PTY_PROBE","literal").current_dir("/tmp").stdin(Stdio::from(p.user.try_clone()?)).stdout(Stdio::from(p.user.try_clone()?)).stderr(Stdio::from(p.user));
 // SAFETY: after fork only async-signal-safe setsid/ioctl and errno conversion execute.
 unsafe {cmd.pre_exec(||{process::setsid().map_err(io::Error::from)?;process::ioctl_tiocsctty(rustix::stdio::stdin()).map_err(io::Error::from)})};
 let mut child=cmd.spawn()?;drop(cmd);let pid=Pid::from_raw(child.id() as i32).unwrap();
 let deadline=Instant::now()+Duration::from_secs(5);let mut all=Vec::new();let mut sent=false;let mut resized=false;
 loop {let mut b=[0;8192];match rustix::io::read(&p.controller,&mut b){Ok(0)=>break,Ok(n)=>all.extend_from_slice(&b[..n]),Err(rustix::io::Errno::AGAIN)=>(),Err(rustix::io::Errno::IO)=>break,Err(e)=>return Err(e.into())};
 if !resized&&all.windows(5).any(|w|w==b"READY"){termios::tcsetwinsize(&p.controller,Winsize{ws_row:5,ws_col:17,ws_xpixel:153,ws_ypixel:85})?;resized=true;}
 if !sent&&all.windows(6).any(|w|w==b"WINCH\n"){assert_eq!(rustix::io::write(&p.controller,b"\xff\0AB")?,4);sent=true;}
 assert!(Instant::now()<deadline,"probe timeout");std::thread::sleep(Duration::from_millis(1));}
 let observed=process::waitid(WaitId::Pid(pid),WaitIdOptions::EXITED|WaitIdOptions::NOHANG|WaitIdOptions::NOWAIT)?;
 assert!(observed.is_some());let _=process::kill_process_group(pid,Signal::KILL);let status=child.wait()?;assert_eq!(status.code(),Some(23));assert!(all.windows(8).any(|w|w==b"ECHO\xff\0AB"));
 let end=all.iter().position(|b|*b==b'\n').unwrap();let text=std::str::from_utf8(&all[..end])?;println!("child_observations={text}");println!("raw_hex={}",all.iter().map(|b|format!("{b:02x}")).collect::<String>());println!("resize={:?} exit={status} WNOWAIT_before_final_group_signal=true",termios::tcgetwinsize(&p.controller)?);
 let _:BTreeMap<String,String>=BTreeMap::new();Ok(())
}
