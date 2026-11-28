# レビュー記録

## タスク点検ログ

- [must][conv:-] T1 第1回: `crates/server/src/runtime/dropped_files/ingress.rs` の監督処理がworkerのsettlementを無期限に待ち、受信完了後も呼出結果が無期限になる。permitの保持と結果待ちの期限を分離して、期限内にUnknownを通知し監督は継続する。対応: cleanup期限までにUnknownを通知して独立監督はsettlementまでpermitを保持する修正済み。実HTTPの未収束回帰・負対照で検証、第2回の独立点検は指摘0件。

- [must][conv:-] T2 第1回: `ws/dropped_file.rs` は4件窓の満杯を判定する前に5件目をdecodeし、一時的にdecoded chunkを5件保持する。decode前に受付枠を検査する修正済み。第2回の独立点検は指摘0件。
