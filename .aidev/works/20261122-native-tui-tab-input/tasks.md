# タスク · Linux TUIの複数ペイン表示と通常入力

T1とT2は入出力と対象の所有が壊れやすいため個別の独立点検を行う。T3とT4は全体点検にまとめる。

- [x] T1 · タブの同じ管理WSで現在のrunへの入力を許可する。
      対象: `crates/tui/src/connection.rs` と `connection/tab.rs`、応答の照合。
      依存: なし
      AC: AC1, AC2
      対象のACKと応答ID、承認済みのバイト数、controlの期限を照合する。独立taskcheckを行う。

- [x] T2 · 入力キューと描画済み選択をまとめる。
      対象: `crates/tui/src/view/tab.rs` と `interactive.rs`。
      依存: T1
      AC: AC1, AC2, AC3
      前後の操作、未送信の破棄、既送信の応答待ち、入力を再開する時点と外側端末復元を扱う。独立taskcheckを行う。

- [x] T3 · CLIから通常起動し、画面の選択表示と案内を提供する。
      対象: `crates/server/src/bin/soda.rs`、TUI入口と文書。
      依存: T2
      AC: AC1, AC3
      `--input --tab` を明示したときに操作を有効にし、既存の閲覧・単一入力を保つ。

- [ ] T4 · 実PTYの受入試験、失敗対照と外部起動を実行する。
      対象: `scripts/` のスモーク、検証とレビュー記録。
      依存: T1, T2, T3
      AC: AC1, AC2, AC3
      実TTYの同時表示、各runの受信・保留・切替・失効と復元を観測する。
