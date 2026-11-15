use serde_json::Value;
use sodashitsu_domain::{Error, SessionDocument};
use std::io::Read;
fn equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, a)| b.get(k).is_some_and(|b| equal(a, b)))
        }
        _ => a == b,
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("expected explicit oracle path")?;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    assert!(bytes.len() <= 8 * 1024 * 1024, "oracle budget");
    let oracle: Value = serde_json::from_slice(&bytes)?;
    let cases = oracle["cases"].as_array().ok_or("missing cases")?;
    assert!(cases.len() >= 328);
    for c in cases {
        let actual = SessionDocument::parse(&serde_json::to_vec(&c["input"])?);
        assert_eq!(
            actual.is_ok(),
            c["accepted"].as_bool().expect("acceptance"),
            "{}",
            c["name"]
        );
        if let Ok(actual) = actual {
            assert!(equal(actual.as_value(), &c["output"]), "{}", c["name"]);
            assert!(equal(
                actual.as_value(),
                SessionDocument::parse(&actual.to_json())?.as_value()
            ));
        }
    }
    let differences = oracle["differences"]
        .as_array()
        .ok_or("missing differences")?;
    assert_eq!(differences.len(), 2);
    for d in differences {
        assert_eq!(
            SessionDocument::parse(d["raw"].as_str().expect("raw").as_bytes()),
            Err(Error::InvalidJson)
        );
    }
    println!(
        "session domain smoke: {} source cases, acceptance/normalization/roundtrip passed; {} explicit JSON boundary refusals; no live state IO or restore",
        cases.len(),
        differences.len()
    );
    Ok(())
}
