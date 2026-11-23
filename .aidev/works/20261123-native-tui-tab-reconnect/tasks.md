# タスク · Linux TUIの複数ペインの再接続

T1とT2は接続と入力の状態を扱うため個別に独立点検する。T3の点検は横断点検で行う。

- [ ] T1 · 同じタブの読み取り専用表示を復帰する。
      対象: `crates/tui/src/view.rs`、`crates/tui/src/view/tab.rs`、`crates/tui/src/connection/tab.rs`。
      依存: なし
      AC: AC1, AC2, AC3
      構造・全runの比較、未確定の投影の拒否、再試行と再投影の期限をつなぐ。固定候補で1・9・32ペインの通常表示を通す。

- [ ] T2 · 操作用タブの全ペインが復帰するまで入力を止める。
      対象: `crates/tui/src/view/tab.rs` と既存 `Interactive`、外側TTY入力。
      依存: T1
      AC: AC1, AC2, AC3
      ローカル選択を保ち、保留中の入力・画像・デコーダー・未読PTYでは復帰を拒む。最後の描画とACKまで通常の入力を破棄する。

- [ ] T3 · 実際の通信断・端末復帰を検証する。
      対象: `scripts/smoke_terminal_tab*.py`、`scripts/smoke`、`docs/tui.md`。
      依存: T1, T2
      AC: AC1, AC2, AC3
      再購読と物理画面、別タブ、保留入力と画像、変更拒否、期限、終了と外側端末の復元を観測する。既存の実PTY検証も固定候補で通す。
