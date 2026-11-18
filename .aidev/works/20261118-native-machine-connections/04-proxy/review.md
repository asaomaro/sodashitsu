# レビュー記録: 別マシンの公開API・転送・CLI

## タスク点検ログ

### T1 R1
CHECK: findings
FINDINGS: 3
- [must] 現在の実ハンドルが Online 閲覧時の接続ID・peerと揃わないときにスコープを発行できる。 — 根拠: crates/server/src/runtime/machines/manager.rs:569 [conv:-]
- [must] open の JSON 配列を構造体が受け付ける。 — 根拠: crates/server/src/runtime/http/machines.rs:169 [conv:-]
- [must] manager の受付停止や保存先不整合のあとも新規 change を202にできる。既知の receiptは維持する。 — 根拠: crates/server/src/runtime/machines/operations.rs:131 [conv:-]

### T1 R2
CHECK: ok
FINDINGS: 0
phaseと実接続/peerの照合、strict object、現在の保存と受付の照合、既知 receipt の維持を再点検した。5つの負対照は実コンパイル後に指定FAILED、bytes/SHA復元済み。実 HTTPとOpenSSHの確認も通過。
