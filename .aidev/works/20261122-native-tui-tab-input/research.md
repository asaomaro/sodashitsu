# 調査 · Linux TUIの複数ペイン表示と通常入力

- 固定TypeScript版の `packages/tui/src/term/PaneRegistry.ts` は可視ペインの購読を保持し、現在の入力と表示をペイン別に扱う。`packages/tui/src/actions/TuiDispatcher.ts` の選択操作は、表示側が対象のpaneIdを持って必要な操作を送る。Rust版の現在Vueは `web/src/client.ts` で、操作対象が現在のアクティブ、描画済み、稼働中で、runIdが一致する場合に `pane_input` を許す。
- Rustの単一ペインは `crates/tui/src/interactive.rs` の既存デコーダーと入力キューを用い、`crates/tui/src/view.rs` で初回投影を管理WSに確認し、実TTYの描画とACKを待っている。 `FIONREAD` 相当の `Terminal::pending_input` により確定前の物理キューの入力も破棄する。`crates/tui/src/input.rs` の既存ショートカットは Ctrl+B Tab・Ctrl+B Shift+Tab の次・前と Ctrl+B Q の終了。
- 複数ペインの `crates/tui/src/connection/tab.rs` は1接続で各ペインの購読・初回確認・ACKを順に進める。接続が保持する実行単位は `Target` のpaneIdとrunId。 `crates/tui/src/view/tab.rs` の描画は最初のACKより前に物理TTY書込みを終える。通常の管理WSのサーバーは既存の入力要求 `pane_input` でrunIdを確認する。
- タブの永続化されたフォーカスは `crates/domain/src/model.rs` にある。通常の選択発生でサーバーを書き換えず、このTUIの入力対象は接続時点のフォーカスと表示中のrunから決める。既存のRust単一ペイン巡回、複数表示スモークの実PTYと通常のプロトコルを再利用する。 [複数表示](../20261122-native-tui-tab-view/test-result.md) [単一の入力](../20261122-native-tui-terminal-input/test-result.md)
