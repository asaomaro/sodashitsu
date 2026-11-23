# タスク · Linux端末でワークスペースを番号で選ぶ

- [x] T1 · 現在の状態から候補一覧と選択先を解決する。
      対象: `crates/tui/src/connection/tab.rs`、`crates/tui/src/navigation.rs`。
      依存: なし
      AC: AC1, AC2, AC3
      同じ管理ソケットから表示順・折りたたみ・UUIDを読み、指定されたワークスペースの現在のタブを開く。独立点検。

- [x] T2 · 一覧を開くキーと一覧中のローカル入力を扱う。
      対象: `crates/tui/src/input.rs`、`input/extended.rs`、`interactive.rs` と単体テスト。
      依存: T1
      AC: AC1, AC2, AC3
      開くキー、数字、Esc、終了、貼り付け境界と修飾を照合する。独立点検。

- [x] T3 · 実端末に一覧を描き、既存のタブ切替と復元に結線する。
      対象: `crates/tui/src/view/tab.rs`、`screen.rs`、`crates/server/src/runtime/panes/hub.rs`。
      依存: T1, T2
      AC: AC1, AC2, AC3
      表示した番号とUUID、期限、リサイズ、旧タブの復元、切替先の描画・ACK・保存を扱う。稼働runがない選択先も同じサーバー照合を通す。独立点検。

- [x] T4 · 実端末とサーバーで選択、並び替え、失敗を観測する。
      対象: `scripts/smoke`、新しい端末試験、`docs/tui.md`。
      依存: T1, T2, T3
      AC: AC1, AC2, AC3
      実レイアウトと入力先のrunを観測し、通常のタブ移動を回帰確認する。全体点検に含める。

## テスト方針

Rustで現在の並び、折りたたみ、文字とキーの境界を確認する。実PTYと外部管理APIで表示行、表示中の並び替え、切替前後の入力先、期限と復元を照合する。
