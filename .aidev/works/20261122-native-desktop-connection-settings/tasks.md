# タスク · Linuxのネイティブ接続先設定

T1とT2はファイルの所有、保存と認証先の選択に関わるため独立点検する。T3は横断点検と最終独立レビューで確認する。

- [x] T1 · 接続先だけの設定を検証し、安全に保存する。
      対象: `crates/desktop-assistant/src/preferences.rs`、既存persistの結線、単体試験。
      依存: なし
      AC: AC1, AC3
      現行スキーマと数値ループバックを確かめ、境界付きの読取りと排他・原子的な置換を用意する。

- [x] T2 · GTK設定画面を通知・会話の既定接続先に結線する。
      対象: `crates/desktop-assistant/src/main.rs` と `src/linux/` の設定・会話。
      依存: T1
      AC: AC1, AC2, AC3
      保存の進行、競合と再読込み、閉鎖を画面に出す。明示URLを優先し、既存の認証とrunを維持する。

- [x] T3 · 実GTKと二つの隔離サーバーで確認する。
      対象: `scripts/smoke`、GTKの隔離試験、`docs/desktop-assistant.md`。
      依存: T1, T2
      AC: AC1, AC2, AC3
      保存・再表示・明示指定・失敗・競合・設定変更後の窓の独立を実操作で検証する。
