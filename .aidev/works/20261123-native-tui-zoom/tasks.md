# タスク · Linux端末版で選択ペインを拡大・復帰する

- [x] T1 · 私有HTTPから表示を照合して現行タブの拡大を変更する。
      対象: `crates/protocol/src/local_tui.rs`、`crates/server/src/runtime` と既存の私有TUI試験。
      依存: なし
      AC: AC1, AC2, AC3
      フォーカス保存の照合を共有する。古い表示の拒否、選択run、ズームの保存・解除、認証を検証する。独立点検。

- [x] T2 · 通常TUIの拡大を既存の表示再開と入力の境界に結線する。
      対象: `crates/tui/src/input.rs`、`interactive.rs`、`connection.rs`、`connection/tab.rs`、`view/tab.rs`。
      依存: T1
      AC: AC1, AC2, AC3
      ローカルキー、同一選択runへの再表示、待機入力の破棄、失敗後の外側端末の復元を確認する。独立点検。

- [x] T3 · 実端末と実サーバーで拡大・復帰を確認する。
      対象: `scripts/smoke`、端末試験、`docs/tui.md`。
      依存: T1, T2
      AC: AC1, AC2, AC3
      実TTYの表示、ACKまでの遮断と同じrun、明示指定と競合による復元を観測する。全体点検に含める。

## テスト方針

既存の私有接続試験のサーバー、実PTY、通常の状態と実行操作を使う。単体で入力境界と照合条件、別作業ツリーのリリース版で実TTYの表示・入力・復元を確認する。
