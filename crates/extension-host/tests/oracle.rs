use serde_json::{Value, json};
use sodashitsu_extension_host::lines::{DEFAULT_LINE_MAX_BYTES, LineItem, LineReader};
fn unhex(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
        .collect()
}
fn value(item: LineItem) -> Value {
    match item {
        LineItem::Line { text, bytes } => json!({"kind":"line","text":text,"bytes":bytes}),
        LineItem::TooLong { bytes } => json!({"kind":"too_long","bytes":bytes}),
        LineItem::BadUtf8 { bytes } => json!({"kind":"bad_utf8","bytes":bytes}),
    }
}
#[test]
fn matches_existing_reader_at_every_action() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/extension-lines.json")).unwrap();
    assert_eq!(
        fixture["source"]["sha256"]["packages/server/src/extensions/lineReader.ts"],
        "f7b343b836b07f12b364693b536341140db0f2f32cf7c737ac3adfad1dfbd46c"
    );
    assert_eq!(fixture["defaultMaxBytes"], DEFAULT_LINE_MAX_BYTES);
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 148);
    let mut total = 0;
    for case in cases {
        let mut reader = case["maxBytes"]
            .as_u64()
            .map_or_else(LineReader::default, |n| LineReader::new(n as usize));
        for (i, step) in case["steps"].as_array().unwrap().iter().enumerate() {
            total += 1;
            let mut actual = Vec::new();
            match step["op"].as_str().unwrap() {
                "push" => {
                    let mut data = unhex(step["hex"].as_str().unwrap())
                        .repeat(step["repeat"].as_u64().unwrap() as usize);
                    if let Some(s) = step["suffix"].as_str() {
                        data.extend(unhex(s));
                    }
                    reader.push(&data);
                }
                "next" => {
                    if let Some(item) = reader.next_item() {
                        actual.push(value(item));
                    }
                }
                "drain" => {
                    while let Some(item) = reader.next_item() {
                        actual.push(value(item));
                    }
                }
                _ => panic!("unknown fixture action"),
            }
            assert_eq!(json!(actual), step["items"], "{} step {i}", case["name"]);
            assert_eq!(
                reader.held_bytes(),
                step["heldBytes"].as_u64().unwrap() as usize,
                "{} step {i}",
                case["name"]
            );
        }
    }
    assert_eq!(total, 2199);
}
