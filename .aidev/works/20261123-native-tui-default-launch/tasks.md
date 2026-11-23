# タスク · Linuxで引数なしのsodaを起動する

- [x] T1 · 状態発見と切り離したサーバー起動。
      対象: `crates/server/src/bin/soda.rs`、`soda/launch.rs`、`runtime/bridge/endpoint.rs::Located`。
      依存: なし
      AC: AC1, AC2, AC3
      未作成と不正状態を区別し、Linuxの子の準備通知、期限、終了コードと継承環境を実装する。独立点検。

- [ ] T2 · 初期タブをプライベート接続から確定する。
      対象: `crates/server/src/runtime/{http.rs,panes/hub.rs,bridge/local_tui.rs}`、`crates/tui/src/connection.rs::Endpoint`。
      依存: T1
      AC: AC1, AC2, AC3
      既存選択と初回作成、再起動後の選択タブの開始をペイン処理内で順序付ける。独立点検。

- [ ] T3 · 引数なし・明示rootの操作用入口を結線する。
      対象: `crates/server/src/bin/soda.rs::terminal_viewer,Signals`、`soda/launch.rs`、`crates/tui/src/view.rs::run_tab`。
      依存: T1, T2
      AC: AC1, AC2, AC3
      稼働済み、起動競合、シグナル、選択失敗時の状態とセッションを扱う。独立点検。

- [ ] T4 · 隔離した実PTYで新規、並行、復元と拒否を観測する。
      対象: `scripts/smoke`、端末用起動確認、`docs/{tui,server-runtime}.md`。
      依存: T1, T2, T3
      AC: AC1, AC2, AC3
      リリースの起動結果を確かめて利用手順を更新する。全体点検に含める。

## テスト方針

子の準備通知のサイズ・分類と環境の単体テスト、プライベートの初期化、公開TCP拒否、同じ状態内の並行操作を検証する。実PTYの外側と内側、サーバーのセッション、認証後の状態とPTY入力を照合する。起動失敗と期限、明示の接続経路は隔離state dirで外部worktreeのreleaseから確認する。
