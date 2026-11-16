# 検証記録（producer実装中）

## T1 開発中の検証
新pure crateのcurrent command/target/ID/format/name/title/size/TTLとbyte/node/depthを検証した。11契約test＋positive doc1/compile-fail2の14 unique passed / 0 failed / 0 skipped。最終codeのcommand/outputは`t1-positive.txt`。clippy全target -D warnings、root fmt -- --checkも通過。実Model/server/画面はまだ実装/結合しておらず、この結果で受入しない。

public Value経路もencoded budgetを数え、escapingを含むdata上限とi64/u64精度を守る。ID/Setにunchecked Deserializeを公開しない。Content/Title/Action/DataのDebugへ本文・題・操作値を出さない。空本文は正規の文字列として許し、空name/formatやnullable optionalを救済しない。

初回はduplicate keyをLimitへ誤分類した。既知のnative JSON Error enumをrootが直読してDuplicateKeyをInvalidへ訂正し、未使用の重複test準備ループも削除した。修正前の指定testを実rebuildして失敗を保存した（`t1-initial-error-classification.txt`）。その後の負対照でも同じ一箇所だけ戻してFAILEDを再確認した。

```text
test duplicate_keys_invalid_utf8_and_oversized_encoded_requests_are_rejected ... FAILED
assertion `left == right` failed
  left: Limit
 right: Invalid
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 10 filtered out; finished in 0.00s
```

## T1 負対照
他edit/build/独立点検を止め、保護一箇所ずつ除去→実cargo rebuild/test→指定FAILEDとexit101を確認→finallyでexact bytes/SHA256復元した。4件のrawは`t1-negative-*.txt`、復元source/test/SHA256は`t1-negative-restoration.json`。復元後に全14とclippy/fmtを再実行した。

|保護|失敗した契約|
|---|---|
|canonical UUID|canonical_non_nil_identity_and_target_cannot_adopt_aliases|
|本文UTF8 byte上限|utf8_content_budget_is_bytes_and_title_budget_is_scalars|
|JSON escaping込みdata上限|send_preserves_null_integer_precision_and_escaped_byte_limits|
|duplicate keyの誤り分類|duplicate_keys_invalid_utf8_and_oversized_encoded_requests_are_rejected|

## consumerへの引継ぎ
Dataのnative integerとVue safe-integerの境界で追加一次照合1回（decisions D2）。data_json envelopeとframeの標準reviver sourceを仕様へ具体化した。Chromium153のabout:blank小試作は`t1-browser-json-probe.cjs/txt`。これは技術的接点の確認で、上記14件や製品browser受入へ加算しない。Node SDKのNode専用codecをbrowserへそのままimportしない。他OS/正式資源測定/実serviceは未検証。
