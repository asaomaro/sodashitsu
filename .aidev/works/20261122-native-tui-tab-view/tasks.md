# タスク · Linux端末のタブ内複数ペイン表示

T1は表示領域、T2は認証・投影、T3は所有権と終了に関わるため個別に独立点検する。T4は横断点検と最終独立レビューで確認する。

- [ ] T1 · 分割ツリーを外側端末の枠に割り付け、同じセルを描く。
      対象: Linux TUIのタブ配置、`crates/tui/src/screen.rs` と配置・描画試験。
      依存: なし
      AC: AC1, AC2
      右・下の比率、縮小、ズーム、複数枠間の画素を検証する。

- [ ] T2 · 一つの管理接続に対象タブと各runの投影を結ぶ。
      対象: `crates/tui/src/connection.rs` の既存RPC・新タブ選択、`projection.rs` の現行投影。
      依存: なし
      AC: AC2, AC3
      対象タブと最大64購読、初回確認、現行state、同じrunとsequenceを結ぶ。

- [ ] T3 · 閲覧専用のCLIと外側端末の描画・終了をつなぐ。
      対象: `crates/server/src/bin/soda.rs`、`crates/tui/src/view.rs` とタブ閲覧ループ。
      依存: T1, T2
      AC: AC1, AC2, AC3
      書き込み完了後のACK、サイズ変更、終了操作と共通の復元を扱う。

- [ ] T4 · 1・9・32ペインを実PTYで検証する。
      対象: 実PTYと通常管理WSの起動試験、`scripts/smoke`、`docs/tui.md`。
      依存: T1, T2, T3
      AC: AC1, AC2, AC3
      実配置と再描画、同じ接続と既存PTY、他タブ・終了・対象交代を照合する。
