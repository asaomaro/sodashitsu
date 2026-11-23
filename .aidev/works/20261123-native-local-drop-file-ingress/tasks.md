# タスク · 単一ファイルのローカル受信

- [x] T1: 現行の名前・サイズ・管理対象ディレクトリの契約を実装する。独立点検対象。
      対象: `crates/protocol/src/dropped_file.rs` / [A1](research.md#a1--typescript版の仕様と実装)
      依存: なし
      AC: AC1, AC3, AC4
- [x] T2: 固定ストリーム、保護した公開と管理物の保持を永続化に実装する。書きかけの再起動時回収と、失敗した受信では期限内の既存物を追い出さないことを検証する。独立点検対象。
      対象: `crates/server/src/runtime/dropped_files/storage.rs`、`crates/persist/src/atomic/directory.rs`、`runtime/dropped_files/storage/tests.rs` / [A3](research.md#a3--プライベート保存と回収) [A4](research.md#a4--メモリーと停止)
      依存: T1
      AC: AC1, AC2, AC3, AC4
- [x] T3: 専用HTTPと物理管理WS・run、サーバー終了を結線し、実PTYで検証する。満杯のキュー、無通信と全体期限、公開前後の切断、応答の喪失と枠再利用も検証する。独立点検対象。
      対象: `crates/server/src/runtime/http/dropped_file.rs` と `runtime/dropped_files.rs`、`runtime/http/dropped_file/tests.rs`、`scripts/smoke_dropped_file.py` / [A2](research.md#a2--現行の接続と実行の保護) [A4](research.md#a4--メモリーと停止)
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4
