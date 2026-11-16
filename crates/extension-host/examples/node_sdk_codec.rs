//! Test-only current producer/consumer for Node SDK interoperability.
use serde_json::{Value, json};
use sodashitsu_extension_host::{
    lines::{LineItem, LineReader},
    reply,
    request::{Request, parse_request},
};
use std::io::{Read, Write};
fn incoming() -> Result<Request, ()> {
    let mut reader = LineReader::default();
    let mut chunk = [0; 8192];
    let mut total = 0;
    loop {
        let count = std::io::stdin().read(&mut chunk).map_err(|_| ())?;
        total += count;
        if count == 0 || total > 4 * 1024 * 1024 + 2 {
            return Err(());
        }
        reader.push(&chunk[..count]);
        if let Some(item) = reader.next_item() {
            return match item {
                LineItem::Line { text, .. } => parse_request(&text).map_err(|_| ()),
                _ => Err(()),
            };
        }
    }
}
fn run() -> Result<(), ()> {
    let mode = std::env::args().nth(1).ok_or(())?;
    let request = if mode == "large" {
        parse_request(r#"{"method":"fixture.large","id":"9909396f-0463-4099-82af-95ac6815ec65"}"#)
            .map_err(|_| ())?
    } else {
        incoming()?
    };
    let line = match mode.as_str() {
        "echo" => reply::success(request.id(), request.params().cloned()),
        "null" => reply::success(request.id(), Some(Value::Null)),
        "error" => reply::failure(request.id(), "unsupported", "private-host-message"),
        "large" => {
            let empty = reply::success(request.id(), Some(json!("")))
                .map_err(|_| ())?
                .ok_or(())?;
            let size = 8 * 1024 * 1024 - 1 - empty.as_str().len();
            reply::success(request.id(), Some(Value::String("x".repeat(size))))
        }
        _ => return Err(()),
    }
    .map_err(|_| ())?
    .ok_or(())?;
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(line.as_str().as_bytes()).map_err(|_| ())?;
    stdout.write_all(b"\n").map_err(|_| ())?;
    stdout.flush().map_err(|_| ())
}
fn main() {
    if run().is_err() {
        eprintln!("Node codec peer failed");
        std::process::exit(2);
    }
}
