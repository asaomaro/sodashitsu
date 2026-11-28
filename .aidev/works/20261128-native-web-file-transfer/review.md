# レビュー記録

## タスク点検ログ

- [must][conv:-] T1 第1回: `crates/server/src/runtime/dropped_files/ingress.rs` の監督処理がworkerのsettlementを無期限に待ち、受信完了後も呼出結果が無期限になる。permitの保持と結果待ちの期限を分離して、期限内にUnknownを通知し監督は継続する。対応: cleanup期限までにUnknownを通知して独立監督はsettlementまでpermitを保持する修正済み。実HTTPの未収束回帰・負対照で検証、第2回の独立点検は指摘0件。

- [must][conv:-] T2 第1回: `ws/dropped_file.rs` は4件窓の満杯を判定する前に5件目をdecodeし、一時的にdecoded chunkを5件保持する。decode前に受付枠を検査する修正済み。第2回の独立点検は指摘0件。

- [must][conv:-] T3 第2回: `TerminalPane.vue::submitFiles` が追加ドロップをClientのBusyで拒む前に操作idとfileCancelを上書きし、元の取消と結果表示を失う。既存操作の所有を維持したまま追加操作を拒否する修正済み。実ブラウザー回帰と修正前負対照で確認。2巡の上限に従い、修正差分の独立再確認はcrossと新規最終レビューに引き継ぐ。

- T4 第1回: owned picker focus復帰・1004の再適用抑制と対応unitの製品差分を独立点検し指摘0件。結合試験・fixture・案内の残り差分はcrossで点検予定。

- T4 第2回: StreamInputの送信失敗理由とClientの期限後reject処理、実worker/Part/Completeとprefix有無の回帰差分5ファイルを固定snapshotで独立点検し、指摘0件。snapshotは `.git/aidev-notification-fixtures/t4-r2-review/`。負対照のsource一時反転と読み取りを分離した。
