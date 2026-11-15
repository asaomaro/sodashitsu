use sodashitsu_protocol::json::{self, Error, Limits};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let limits = Limits::default();
    let value=json::parse(br#"{"id":9007199254740993,"text":"\ufeff\u64cd\u8235\u5ba4\ud83d\ude00","values":[true,null,0.5544344855730212]}"#,limits)?;
    assert_eq!(value["id"].as_u64(), Some(9_007_199_254_740_993));
    assert_eq!(value["text"], "\u{feff}操舵室😀");
    let wire = json::encode(&value, limits)?;
    assert_eq!(json::parse(wire.as_bytes(), limits)?, value);
    assert_eq!(
        json::parse(br#"{"a":0,"a":1}"#, limits),
        Err(Error::DuplicateKey)
    );
    assert_eq!(
        json::parse(
            b"[0,1,2]",
            Limits {
                max_nodes: 3,
                ..limits
            }
        ),
        Err(Error::NodeLimit)
    );
    assert_eq!(
        json::encode(
            &value,
            Limits {
                output_bytes: 1,
                ..limits
            }
        ),
        Err(Error::OutputLimit)
    );
    println!(
        "native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)"
    );
    Ok(())
}
