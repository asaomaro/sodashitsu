//! Strict native wrapper command construction and recognition.
use sodashitsu_protocol::statusline_wrap::{self, Original};
use std::path::Path;

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
pub fn command(arg: &str, state: &Path) -> Result<String, ()> {
    statusline_wrap::decode_original(arg)?;
    let path = state.to_str().ok_or(())?;
    if !state.is_absolute() || path.len() > 4096 || path.as_bytes().contains(&0) {
        return Err(());
    }
    Ok(format!(
        "sodactl statusline-run --original {} --state {}",
        quote(arg),
        quote(path)
    ))
}
pub fn recognize(input: &str, state: &Path) -> Result<Original, ()> {
    let path = state.to_str().ok_or(())?;
    let suffix = format!("' --state {}", quote(path));
    let arg = input
        .strip_prefix("sodactl statusline-run --original '")
        .and_then(|s| s.strip_suffix(&suffix))
        .ok_or(())?;
    let original = statusline_wrap::decode_original(arg)?;
    if command(arg, state)? != input {
        return Err(());
    }
    Ok(original)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quotes_exact_state_path_and_refuses_changed_command() {
        let arg = statusline_wrap::encode_original(&Original::Sidecar { version: 1 }).unwrap();
        let state = Path::new("/tmp/a' b/state.json");
        let text = command(&arg, state).unwrap();
        assert!(matches!(
            recognize(&text, state),
            Ok(Original::Sidecar { .. })
        ));
        assert!(recognize(&(text + "; echo x"), state).is_err());
    }
}
