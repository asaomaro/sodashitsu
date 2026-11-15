use sodashitsu_extension_host::flow::{
    DebtBucket, INPUT_BYTE_RATE, REQUEST_RATE, Rate, STDERR_BYTE_RATE, TOTAL_INPUT_BYTE_RATE,
    TokenBucket,
};
#[test]
fn native_burst_refill_refund_and_received_debt() {
    let rate = Rate::new(10, 20).unwrap();
    let mut token = TokenBucket::new(rate);
    assert!(token.take(100, 20));
    assert!(!token.take(100, 1));
    assert!(!token.take(150, 1));
    assert!(token.take(200, 1));
    // A refused larger request does not consume the remaining balance.
    token.refund(2);
    assert!(!token.take(200, 3));
    assert!(token.take(200, 2));
    token.refund(u32::MAX);
    assert!(!token.take(200, 21));
    assert!(token.take(200, 20));
    assert!(token.take(300, 1));
    assert!(!token.take(299, 1));
    let mut debt = DebtBucket::new(rate);
    assert_eq!(debt.consume(0, 20), 0);
    assert_eq!(debt.consume(0, 15), 1500);
    assert_eq!(debt.consume(1000, 0), 500);
    assert_eq!(debt.consume(1500, 0), 0);
    // Long idle refills to burst only; received bytes are charged in full.
    assert_eq!(debt.consume(10000, 21), 100);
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
