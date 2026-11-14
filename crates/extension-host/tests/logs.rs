use serde_json::{Value, json};
use sodashitsu_extension_host::logs::{LOG_CHUNK_BYTES, LOG_LINES, LOG_UNITS, LogBuffer, LogError};
#[test]
fn original_stderr_all_steps() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/extensions/stderr.json")).unwrap();
    assert_eq!(
        fixture["limits"],
        json!({"lines":LOG_LINES,"utf16Units":LOG_UNITS,"inputChunkBytes":LOG_CHUNK_BYTES})
    );
    let traces = fixture["traces"].as_array().unwrap();
    assert_eq!(traces.len(), 45);
    for t in traces {
        let mut log = LogBuffer::default();
        let ops = t["ops"].as_array().unwrap();
        let expected = t["expected"].as_array().unwrap();
        assert_eq!(ops.len(), expected.len());
        for (index, (op, want)) in ops.iter().zip(expected).enumerate() {
            match op["kind"].as_str().unwrap() {
                "push" => {
                    let hex = op["hex"].as_str().unwrap();
                    let bytes: Vec<_> = (0..hex.len())
                        .step_by(2)
                        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                        .collect();
                    log.push(&bytes).unwrap();
                }
                "end" => log.finish(),
                kind => panic!("{kind}"),
            }
            let s = log.snapshot();
            assert_eq!(
                json!({"lines":s.lines,"dropped":s.dropped}),
                *want,
                "{} step{index}",
                t["name"]
            );
        }
    }
}
#[test]
fn oversized_or_finished_push_does_not_mutate() {
    let mut log = LogBuffer::default();
    log.push(b"secret").unwrap();
    assert_eq!(
        log.push(&vec![b'x'; LOG_CHUNK_BYTES + 1]),
        Err(LogError::TooLarge)
    );
    assert_eq!(
        log.snapshot().lines,
        vec!["secret".encode_utf16().collect::<Vec<_>>()]
    );
    log.finish();
    assert_eq!(log.push(b"new"), Err(LogError::Finished));
    log.finish();
    assert_eq!(log.snapshot().lines.len(), 1);
    assert!(!format!("{log:?}").contains("secret"));
    assert!(!format!("{:?}", log.snapshot()).contains("secret"));
}
#[test]
fn full_ring_and_partial_line_have_fixed_unit_bounds() {
    let mut log = LogBuffer::default();
    let chunk = vec![b'x'; 4096];
    for _ in 0..300 {
        log.push(&chunk).unwrap();
    }
    log.push(b"tail").unwrap();
    let s = log.snapshot();
    assert_eq!(s.dropped, 100);
    assert_eq!(s.lines.len(), 201);
    assert_eq!(s.lines.iter().map(Vec::len).sum::<usize>(), 200 * 4096 + 4);
    log.finish();
    let s = log.snapshot();
    assert_eq!(s.dropped, 101);
    assert_eq!(s.lines.len(), 200);
    assert!(s.lines.iter().all(|line| line.len() <= 4096));
}
