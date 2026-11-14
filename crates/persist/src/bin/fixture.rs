#[cfg(target_os = "linux")]
mod linux {
    use sodashitsu_persist::{
        Error, Kind, Result, Stage,
        atomic::PreparedWrite,
        file::{BoundedFile, ParentDir, ReadPolicy},
        lock::{LockLease, LockOptions},
        operation::{OperationPool, Outcome},
    };
    use std::{
        io::{self, Write},
        path::{Path, PathBuf},
        time::Duration,
    };
    fn announce_and_wait() -> Result<()> {
        println!("ready");
        io::stdout()
            .flush()
            .map_err(|e| Error::from_io(e, Stage::Operation))?;
        let mut bytes = [0; 1];
        std::io::Read::read_exact(&mut io::stdin(), &mut bytes)
            .map_err(|e| Error::from_io(e, Stage::Operation))?;
        Ok(())
    }
    async fn finished<T>(op: sodashitsu_persist::operation::Operation<T>) -> Result<T> {
        match op.wait().await {
            Outcome::Finished(r) => r,
            _ => Err(Error::new(Kind::TimedOut, Stage::Operation)),
        }
    }
    pub async fn run() -> Result<()> {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        let pool = OperationPool::new();
        if args.len() == 2 && args[0] == "hold" {
            let root = PathBuf::from(&args[1]);
            finished(pool.start(Duration::from_secs(10), move |ctx| {
                let parent = ParentDir::open(ctx, &root)?;
                let lease =
                    LockLease::acquire(ctx, &parent, Path::new("state"), LockOptions::default())?;
                announce_and_wait()?;
                lease.release()
            })?)
            .await?;
        } else if args.len() == 3 && args[0] == "counter" {
            let root = PathBuf::from(&args[1]);
            let count = args[2]
                .to_str()
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|n| (1..=100).contains(n))
                .ok_or_else(|| Error::new(Kind::InvalidLimit, Stage::Operation))?;
            announce_and_wait()?;
            for _ in 0..count {
                let root = root.clone();
                finished(pool.start(Duration::from_secs(10), move |ctx| {
                    let parent = ParentDir::open(ctx, &root)?;
                    let lease = LockLease::acquire(
                        ctx,
                        &parent,
                        Path::new("state"),
                        LockOptions {
                            retry: Duration::from_millis(1),
                            ..LockOptions::default()
                        },
                    )?;
                    let raw = BoundedFile::open_at(
                        ctx,
                        &parent,
                        Path::new("state"),
                        ReadPolicy::private(32)?,
                    )?
                    .read(ctx)?;
                    let value = std::str::from_utf8(&raw)
                        .ok()
                        .and_then(|s| s.parse::<u64>().ok())
                        .and_then(|n| n.checked_add(1))
                        .ok_or_else(|| Error::new(Kind::InvalidLimit, Stage::Read))?;
                    ctx.wait(Duration::from_millis(1))?;
                    PreparedWrite::prepare(
                        ctx,
                        &parent,
                        Path::new("state"),
                        value.to_string().as_bytes(),
                    )?
                    .commit(ctx, Some(&lease))?;
                    lease.release()
                })?)
                .await?;
            }
        } else {
            return Err(Error::new(Kind::InvalidPath, Stage::Operation));
        }
        println!("done");
        Ok(())
    }
}
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), sodashitsu_persist::Error> {
    linux::run().await
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("unsupported persistence fixture platform");
    std::process::exit(2)
}
