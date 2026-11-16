#[cfg(target_os = "linux")]
fn main() {
    use serde_json::json;
    use std::{
        io::{self, BufRead, Write},
        process::Command,
        time::Duration,
    };
    let mode = std::env::args().nth(1).unwrap_or_else(|| "echo".into());
    if mode == "server" {
        server_peer();
        return;
    }
    if mode == "controller" {
        controller_peer();
        return;
    }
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
        #[cfg(feature = "json")]
        "json-boundary" => {
            let data: serde_json::Value =
                serde_json::from_str(include_str!("../../../../fixtures/process/native-rpc.json"))
                    .unwrap();
            let mut input = io::stdin().lock().lines();
            assert_eq!(input.next().unwrap().unwrap(), "go");
            for peer in data["cases"].as_array().unwrap() {
                println!("{}", peer["line"].as_str().unwrap());
                io::stdout().flush().unwrap();
                if !peer["expected"].is_null() {
                    let received: serde_json::Value =
                        serde_json::from_str(&input.next().unwrap().unwrap()).unwrap();
                    assert_eq!(received, peer["expected"]);
                }
            }
            println!("{{\"method\":\"fixture.done\"}}");
            io::stdout().flush().unwrap();
            assert!(input.next().is_none());
        }

        "environment" => {
            for key in [
                "SODACTL_URL",
                "SODACTL_TOKEN",
                "SODA_PANE_ID",
                "SODA_AGENT_REPORT_SOCKET",
                "SODA_PANE_SOCKET",
                "SODA_SESSION",
                "SODA_HANDOFF_NONCE",
                "SODA_ACTIVE_WORKSPACE_ID",
                "SODA_ACTIVE_TAB_ID",
                "SODA_ACTIVE_PANE_ID",
                "SODA_ACTIVE_PANE_CWD",
                "SODA_COMMAND_ID",
            ] {
                assert!(std::env::var_os(key).is_none(), "stale capability present");
            }
            for (key, value) in [
                ("SODA_EXTENSION_ID", "fixture.extension"),
                ("SODA_EXTENSION_SCOPE", "project"),
                (
                    "SODA_EXTENSION_RUN_ID",
                    "00000000-0000-4000-8000-000000000001",
                ),
                ("SODA_SERVER_URL", "http://127.0.0.1:4000"),
                ("API_KEY", "synthetic-custom"),
            ] {
                assert!(
                    std::env::var_os(key).as_deref() == Some(std::ffi::OsStr::new(value)),
                    "incorrect environment"
                );
            }
            assert_eq!(
                std::env::var_os("SODA_PROJECT_ROOT").unwrap(),
                std::env::current_dir().unwrap()
            );
            assert_eq!(
                std::env::args().nth(2).unwrap(),
                "space ; $(literal) 操舵室"
            );
            println!("{}", json!({"envOk":true}));
            io::stdout().flush().unwrap();
            for line in io::stdin().lock().lines() {
                println!("{}", line.unwrap());
                io::stdout().flush().unwrap();
            }
        }
        "input" => {
            let stdin = io::stdin();
            let mut lines = stdin.lock().lines();
            assert_eq!(lines.next().unwrap().unwrap(), "go");
            let mut err = io::stderr().lock();
            err.write_all(&[0xe6, 0x93]).unwrap();
            err.flush().unwrap();
            err.write_all(&[0x8d, b'\n', 0xff, b'\n']).unwrap();
            err.write_all("\x1bsafe\u{202e}\ntail".as_bytes()).unwrap();
            err.flush().unwrap();
            drop(err);
            for i in 0..6 {
                println!("{}", json!({"method":"m","id":i}));
            }
            io::stdout().flush().unwrap();
            for line in lines {
                let _ = line.unwrap();
            }
        }
        "requests" => {
            let mut out = io::stdout().lock();
            out.write_all(b"\xff\nx\n").unwrap();
            out.write_all(&vec![b'x'; 4 * 1024 * 1024 + 1]).unwrap();
            out.write_all(b"\n").unwrap();
            out.write_all(b"{\"method\":\"m\",\"id\":\"native-request\",\"params\":{\"x\":1}}\n")
                .unwrap();
            for _ in 0..19 {
                out.write_all(b"x\n").unwrap();
            }
            out.write_all(b"{\"method\":\"m\"}\n").unwrap();
            for _ in 0..20 {
                out.write_all(b"x\n").unwrap();
            }
            out.write_all(b"{\"method\":\"after-stop\"}\n").unwrap();
            out.flush().unwrap();
            // Keep the leader alive until the test requests shutdown.
            for line in io::stdin().lock().lines() {
                let _ = line.unwrap();
            }
        }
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

#[cfg(target_os = "linux")]
fn controller_peer() {
    use serde_json::Value;
    use std::io::{self, BufRead, Write};
    let mut input = io::stdin().lock().lines();
    let hello: Value = serde_json::from_str(&input.next().unwrap().unwrap()).unwrap();
    assert_eq!(hello["type"], "ext.hello");
    assert_eq!(hello["v"], 1);
    assert_eq!(
        hello["runId"],
        std::env::var("SODA_EXTENSION_RUN_ID").unwrap()
    );
    assert_eq!(
        hello["extension"]["id"],
        std::env::var("SODA_EXTENSION_ID").unwrap()
    );
    assert_eq!(
        hello["methods"],
        serde_json::json!(["ext.features", "ext.panes"])
    );
    let panes: Value = serde_json::from_str(&input.next().unwrap().unwrap()).unwrap();
    assert_eq!(panes["type"], "ext.panes");
    for (id, method) in [
        ("features", "ext.features"),
        ("panes", "ext.panes"),
        ("unsupported", "fixture.unsupported"),
    ] {
        println!("{}", serde_json::json!({"id":id,"method":method}));
        io::stdout().flush().unwrap();
        loop {
            let result: Value = serde_json::from_str(&input.next().unwrap().unwrap()).unwrap();
            if result["type"] == "ext.panes" {
                continue;
            }
            assert_eq!(result["type"], "ext.result");
            assert_eq!(result["id"], id);
            match id {
                "features" => assert_eq!(result["result"]["methods"], hello["methods"]),
                "panes" => assert_eq!(
                    result["result"][0]["id"],
                    "00000000-0000-4000-8000-000000000002"
                ),
                _ => assert_eq!(result["error"]["code"], "unsupported"),
            }
            break;
        }
    }
    eprintln!("controller peer verified");
    while input.next().is_some() {}
}

#[cfg(target_os = "linux")]
fn server_peer() {
    use serde_json::{Value, json};
    use std::io::{self, BufRead, Write};
    let mut input = io::stdin().lock().lines();
    let hello: Value = serde_json::from_str(&input.next().unwrap().unwrap()).unwrap();
    assert_eq!(hello["type"], "ext.hello");
    assert_eq!(hello["v"], 1);
    assert_eq!(
        hello["runId"],
        std::env::var("SODA_EXTENSION_RUN_ID").unwrap()
    );
    assert_eq!(
        hello["extension"]["id"],
        std::env::var("SODA_EXTENSION_ID").unwrap()
    );
    for method in [
        "ext.features",
        "ext.panes",
        "display.set",
        "display.list",
        "display.close",
        "display.features",
    ] {
        assert!(
            hello["methods"]
                .as_array()
                .unwrap()
                .iter()
                .any(|value| value == method)
        );
    }
    assert!(
        !hello["methods"]
            .as_array()
            .unwrap()
            .iter()
            .any(|value| value == "ext.approve")
    );
    assert!(std::env::var_os("SODACTL_TOKEN").is_none());
    assert!(std::env::var_os("SODA_PANE_ID").is_none());
    eprintln!(
        "{}",
        json!({"event":"ready","kind":"native","pid":std::process::id(),"run_id":hello["runId"],
        "url":std::env::var("SODA_SERVER_URL").unwrap(),"cwd":std::env::current_dir().unwrap(),"home":std::env::var("HOME").unwrap()})
    );
    for (id, method) in [
        ("features", "ext.features"),
        ("panes", "ext.panes"),
        ("unsupported", "ext.approve"),
    ] {
        println!("{}", json!({"id":id,"method":method}));
    }
    io::stdout().flush().unwrap();
    let mut replies = std::collections::BTreeSet::new();
    for line in input {
        let message: Value = serde_json::from_str(&line.unwrap()).unwrap();
        match message["type"].as_str().unwrap() {
            "ext.panes" => eprintln!("{}", json!({"event":"panes","panes":message["panes"]})),
            "ext.result" => {
                let id = message["id"].as_str().unwrap();
                match id {
                    "features" => {
                        assert_eq!(message["result"]["methods"], hello["methods"]);
                        assert_eq!(
                            message["result"]["display"]["features"],
                            hello["display"]["features"]
                        );
                        for format in ["panel", "band", "text", "markdown", "html"] {
                            assert!(
                                message["result"]["display"]["features"]
                                    .as_array()
                                    .unwrap()
                                    .iter()
                                    .any(|value| value == format)
                            );
                        }
                    }
                    "panes" => {
                        assert_eq!(message["ok"], true);
                        eprintln!("{}", json!({"event":"panes","panes":message["result"]}));
                    }
                    "unsupported" => assert_eq!(message["error"]["code"], "unsupported"),
                    _ => panic!("unexpected response"),
                }
                replies.insert(id.to_owned());
                if replies.len() == 3 {
                    eprintln!("{}", json!({"event":"verified"}));
                }
            }
            _ => panic!("unexpected message"),
        }
    }
}
