use sodashitsu_extension_host::flow::{
    DebtBucket, INPUT_BYTE_RATE, REQUEST_RATE, Rate, STDERR_BYTE_RATE, TOTAL_INPUT_BYTE_RATE,
    TokenBucket,
};
#[test]
fn original_bucket_oracles() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/extensions/flow-control.json"
    ))
    .unwrap();
    let cases = fixture["rates"].as_array().unwrap();
    assert_eq!(cases.len(), 8);
    for case in cases {
        let rate = Rate::new(
            case["rate"]["perSec"].as_u64().unwrap().try_into().unwrap(),
            case["rate"]["burst"].as_u64().unwrap().try_into().unwrap(),
        )
        .unwrap();
        let mut token = TokenBucket::new(rate);
        let mut debt = DebtBucket::new(rate);
        let ops = case["ops"].as_array().unwrap();
        assert_eq!(ops.len(), 220);
        for (i, op) in ops.iter().enumerate() {
            let n = op["n"].as_u64().unwrap().try_into().unwrap();
            match op["action"].as_str().unwrap() {
                "refund" => token.refund(n),
                "take" => assert_eq!(
                    token.take(op["now"].as_u64().unwrap(), n),
                    op["result"].as_bool().unwrap(),
                    "trace {} op {i}",
                    case["kind"]
                ),
                "consume" => assert_eq!(
                    debt.consume(op["now"].as_u64().unwrap(), n),
                    op["result"].as_u64().unwrap(),
                    "trace {} op {i}",
                    case["kind"]
                ),
                _ => panic!("unknown fixture operation"),
            }
        }
    }
}
#[test]
fn invalid_rates_rejected_and_standard_rates_preserved() {
    assert!(Rate::new(0, 1).is_err());
    assert!(Rate::new(1, 0).is_err());
    for (rate, per_sec, burst) in [
        (REQUEST_RATE, 50, 100),
        (INPUT_BYTE_RATE, 2 * 1024 * 1024, 8 * 1024 * 1024),
        (TOTAL_INPUT_BYTE_RATE, 8 * 1024 * 1024, 16 * 1024 * 1024),
        (STDERR_BYTE_RATE, 256 * 1024, 1024 * 1024),
    ] {
        assert_eq!(rate.per_sec(), per_sec);
        assert_eq!(rate.burst(), burst);
    }
}
#[test]
fn rollback_and_fractional_debt_wait() {
    let rate = Rate::new(3, 1).unwrap();
    let mut debt = DebtBucket::new(rate);
    assert_eq!(debt.consume(1000, 2), 334);
    assert_eq!(debt.consume(500, 0), 334);
    assert_eq!(debt.consume(1333, 0), 1);
    assert_eq!(debt.consume(1334, 0), 0);
    let mut token = TokenBucket::new(rate);
    assert!(token.take(1000, 1));
    assert!(!token.take(500, 1));
    assert!(!token.take(1333, 1));
    assert!(token.take(1334, 1));
    token.refund(u32::MAX);
    assert!(!token.take(1334, 2));
    assert!(token.take(1334, 1));
}
