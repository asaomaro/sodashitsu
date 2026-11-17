use serde_json::json;
use sodashitsu_extension_sdk::{
    ErrorKind,
    artifact::{Open, Reference, Stamp},
};
#[test]
fn reference_requires_exact_current_shape_and_redacts_bearer() {
    let token = "a".repeat(64);
    let valid =
        json!({"token":token,"path":format!("/display-artifacts/{token}"),"expires_in_ms":900000});
    let reference = Reference::from_value(valid.clone()).unwrap();
    assert_eq!(reference.path(), valid["path"].as_str().unwrap());
    assert_eq!(reference.expires_in_ms(), 900000);
    assert!(!format!("{reference:?}").contains(&token));
    for (key, value) in [
        ("path", json!("/ws")),
        ("token", json!("A".repeat(64))),
        ("expires_in_ms", json!(900001)),
        ("extra", json!(true)),
    ] {
        let mut bad = valid.clone();
        bad[key] = value;
        assert_eq!(
            Reference::from_value(bad).unwrap_err().kind(),
            ErrorKind::Protocol
        );
    }
}
#[test]
fn request_preserves_exact_stamp_and_rejects_old_or_escaping_values() {
    let stamp = Stamp::new(7, u64::MAX, u64::MAX, -1, 999999999).unwrap();
    let value = json!({"pane_id":"9909396f-0463-4099-82af-95ac6815ec65","instance_id":"9909396f-0463-4099-82af-95ac6815ec66","path":"output/report.html","kind":"html","stamp":stamp});
    let request = Open::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(request).unwrap(), value);
    for path in ["../x", "/x", "x//y", "x/./y", "C:x", "x\\y"] {
        let mut bad = value.clone();
        bad["path"] = json!(path);
        assert!(Open::from_value(bad).is_err());
    }
    let mut bad = value;
    bad["stamp"]["inode"] = json!(18446744073709551615u64);
    assert!(Open::from_value(bad).is_err());
}
#[cfg(target_os = "linux")]
#[test]
fn actual_filesystem_stamp_uses_exact_linux_metadata() {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::metadata("Cargo.toml").unwrap();
    let stamp = sodashitsu_extension_sdk::artifact::stamp(&metadata).unwrap();
    assert_eq!(stamp.size(), metadata.len());
    assert_eq!(stamp.inode(), metadata.ino());
    assert_eq!(stamp.device(), metadata.dev());
    assert_eq!(stamp.modified_seconds(), metadata.mtime());
    assert_eq!(stamp.modified_nanos(), metadata.mtime_nsec() as u32);
}
