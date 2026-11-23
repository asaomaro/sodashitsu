use serde::Serialize;
use sodashitsu_server::auth::Secret;
use std::io::{self, Write};

pub(super) const DAEMON_COMMAND: &str = "__serve-detached";
const MAX_READY_BYTES: usize = 256;

#[derive(Serialize)]
struct Ready<'a> {
    url: &'a str,
    token: Option<&'a str>,
}

fn ready_frame(url: &str, token: Option<&Secret>) -> Option<Vec<u8>> {
    let mut frame = serde_json::to_vec(&Ready {
        url,
        token: token.map(Secret::expose),
    })
    .ok()?;
    frame.push(b'\n');
    (frame.len() <= MAX_READY_BYTES).then_some(frame)
}

pub(super) fn announce(url: &str, token: Option<&Secret>) {
    if let Some(frame) = ready_frame(url, token) {
        let mut pipe = io::stdout().lock();
        // The server keeps running if its TUI closes before reading readiness.
        let _ = pipe.write_all(&frame).and_then(|()| pipe.flush());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn report_is_one_bounded_frame_with_an_optional_token() {
        let url = "http://127.0.0.1:12345";
        let token = Secret::from_bytes([7; 32]);
        for input in [Some(&token), None] {
            let frame = ready_frame(url, input).unwrap();
            assert_eq!(frame.last(), Some(&b'\n'));
            assert_eq!(frame.iter().filter(|&byte| *byte == b'\n').count(), 1);
            assert_eq!(
                serde_json::from_slice::<Value>(&frame).unwrap(),
                json!({"url":url, "token":input.map(Secret::expose)})
            );
        }
        assert!(ready_frame(&"x".repeat(MAX_READY_BYTES), None).is_none());
    }
}
