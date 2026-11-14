#[cfg(target_os = "linux")]
fn main() {
    use serde_json::json;
    use std::{
        io::{self, BufRead, Write},
        process::Command,
        time::Duration,
    };
    let mode = std::env::args().nth(1).unwrap_or_else(|| "echo".into());
    if matches!(
        mode.as_str(),
        "ignore" | "grandchild" | "descendants" | "orphan"
    ) {
        // Test process only. SIG_IGN is set before creating threads or other work.
        unsafe {
            nix::sys::signal::signal(
                nix::sys::signal::Signal::SIGTERM,
                nix::sys::signal::SigHandler::SigIgn,
            )
            .unwrap();
        }
    }
    if mode == "grandchild" {
        println!("{}", json!({"grandchildPid":std::process::id()}));
        io::stdout().flush().unwrap();
        loop {
            std::thread::sleep(Duration::from_secs(60));
        }
    }
    println!("{}", json!({"ready":mode,"leaderPid":std::process::id()}));
    io::stdout().flush().unwrap();
    eprintln!("fixture diagnostic");
    match mode.as_str() {
        "echo" => {
            for line in io::stdin().lock().lines() {
                println!("{}", line.unwrap());
                io::stdout().flush().unwrap();
            }
        }
        "partial" => {
            let mut out = io::stdout().lock();
            out.write_all(&[0xe6, 0x93]).unwrap();
            out.flush().unwrap();
            std::thread::sleep(Duration::from_millis(20));
            out.write_all(&[0x8d, b'\n', 0xff, b'\n', b't', b'a', b'i', b'l'])
                .unwrap();
            out.flush().unwrap();
        }
        "idle" | "ignore" => loop {
            std::thread::sleep(Duration::from_secs(60));
        },
        "close-stdin" => {
            nix::unistd::close(0).unwrap();
            loop {
                std::thread::sleep(Duration::from_secs(60));
            }
        }
        "flood-stdout" => {
            let mut out = io::stdout().lock();
            let mut data = vec![b'x'; 1024 * 1024];
            data.push(b'\n');
            loop {
                if out.write_all(&data).is_err() {
                    break;
                }
                out.flush().unwrap();
            }
        }
        "flood-stderr" => {
            let mut out = io::stderr().lock();
            let data = vec![b'e'; 4096];
            loop {
                if out.write_all(&data).is_err() {
                    break;
                }
                out.flush().unwrap();
            }
        }
        "descendants" | "orphan" => {
            let mut child = Command::new(std::env::current_exe().unwrap())
                .arg("grandchild")
                .spawn()
                .unwrap();
            if mode == "orphan" {
                std::thread::sleep(Duration::from_millis(200));
                std::process::exit(7);
            }
            let _ = child.wait();
        }
        _ => std::process::exit(2),
    }
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("process fixture: unsupported platform");
    std::process::exit(2);
}
