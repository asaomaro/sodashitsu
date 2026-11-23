# タスク · 連携の発火を裏付ける状態観測

- [x] T1。単調時刻、既存の画面根拠、実行と担当のUUIDを使い、起動3秒、初回、作業中→空、未知、承認解消と一時的な未知、5秒の境界を扱う固定サイズの状態を実装する。3秒直前と3秒ちょうど、最後の観測から4.999秒と5秒、古い・同時刻で番号を戻さないことを明示時刻で検証する。承認→未知→同じ承認は元の番号、確認した解消後は新規番号を期待する。独立点検対象。
      対象 `crates/agent-observation/src/tracker/timeline.rs` と状態の単体試験。[固定元](research.md#a1--固定元の状態と猶予)
      依存: なし
      AC: AC1, AC2, AC3
- [x] T2。既存の `Tracker` が現在の前面と同一と採用した観測を、明示で有効な場合だけT1に渡す。違うrunや別の観測器のサンプルを拒否し、切断・期限・再有効化で旧状態を返さず、通常返信と入力像の認可を維持する。独立点検対象。
      対象 `crates/agent-observation/src/{lib.rs,tracker.rs}`。[現行Rust](research.md#a2--現行のrustの観測)
      依存: T1
      AC: AC1, AC2, AC3, AC4
- [x] T3。隔離した実PTY、採用した実前面の実行ファイル、実VTを使い、run・担当UUIDと未知／作業中／完了／承認回の値を照合する。別の実PTYの前面から採ったサンプルと、前面の別実行への切替で旧連携状態が使えないことを確認する。同じ実プロセスで無効化・再有効化し、通常の担当UUIDは同じで連携側だけ新しい基準になることを実VTで確かめる。`cargo test --locked -p sodashitsu-agent-observation` と、独立作業ツリーでこのコマンドを繰り返す `aidev smoke` の結果を `test-result.md` に記録する。
      対象 `crates/agent-observation/src/tracker/tests.rs` と検証記録。[発火の契約](research.md#a3--発火側の契約と試験)
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4
