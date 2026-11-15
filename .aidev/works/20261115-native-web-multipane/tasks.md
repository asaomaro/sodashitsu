# タスク: 複数ペイン

## 方針 / 順序
4task直列、T1→T2→T3→T4。serverとfrontendの共同結線が必要で30product files未満、subtask化しない。root実装、T1–T3重要taskcheck。T4は当初test/doc主体だったがzoom focus回帰修正を含むため重要taskcheckも実施する（D8）。全体fresh finalは省略しない。各taskをlocal commit、pushは親全task後のみ。正式性能/3OSを本leafで完了扱いしない。

## チェックリスト
- [x] T1: 64購読・接続全体1transaction・round-robinをserverへ実装
  対象: `crates/server/src/runtime/ws.rs` Subscription/changed/run/transmit、`crates/server/tests/terminal_stream.rs` capacity/ACK integration
  依存: なし
  AC: AC2, AC5, AC6
  検証: actual64購読/65番目capacity、unsubscribe/不正ACK、1in-flightと公平性、既存stream tests。重要taskcheck後local commit。
- [x] T2: visible群とactive入力を分離し共有budget/resizeを実装
  対象: `web/src/client.ts` Hooks/receive/select/input/fence、`web/src/protocol.ts` TerminalModel、新規`web/src/resize.ts`、`web/tests/client.test.ts` と新規resize/model budget unit、`App.vue`のcurrent API呼出追随と既存browser初回paintケースの再接続追随のみ（同時layoutはT3）
  依存: T1
  AC: AC2, AC3, AC5, AC6, AC-I4
  検証: perPane model/ACK/run、view競合/reconnect/latepaint、64/65上限・aggregate/queue、input旧jobs破棄、resize bounded/latest。旧single select adapterを残さない。重要taskcheck後local commit。
- [x] T3: recursive layout・pane単位描画・比率/zoom・focusを結線
  対象: `web/src/App.vue` hooks/choose/watch/template、`web/src/components/TerminalPane.vue`、新規`PaneView.vue`/`PaneLayout.vue`、`web/src/style.css`、`web/src/workspace.ts`のresize_split/zoom_pane current variant追加、既存`web/tests/browser.spec.ts` active locator/API追随
  依存: T2
  AC: AC1, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: type/unit/build/既存19browser、DOM枠/active/key、status/paint待ちfocus、preview取消/保存、close確認race維持。重要taskcheck後local commit。
- [x] T4: 実多数pane/相互作用検証と利用者文書
  対象: `web/tests/browser.spec.ts` とfixture helper、必要なら新規multipane browser spec、`web/src/App.vue::{zoom,visibleKey watcher}`のUI focus/生存pane所有、`web/src/client.ts::protocol`の観測上限理由保持、`web/src/resize.ts`の受理済み結果通知/元owner、`web/tests/client.test.ts`と`crates/server/tests/terminal_stream.rs`のreadiness条件、`docs/` current Web利用文書、本work test-result/evidence
  依存: T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 1/9/32実PTY DOM、64boundary実結線、keyboard/mouse/paste/IME/size/zoom/tab/reconnect/focus races、390px/desktop screenshotをroot目視。修正を生んだcaseはfix-only負対照/実build/厳密復元。zoom focus回帰修正が必要になったためT4も重要taskcheck、続いてcross、local commit。

## 全体ゲート
crossはorigin pane/run・render-before-ACK・hidden解放・focus intent・budgetを横断点検。scoped final unit/build/browserを重複計上せず記録、committed外部worktreeの独立targetで17smokes（config exact復元）、fresh context finalと必要な再review、verify strict、親T6の残scope更新。leaf deliver後も次taskへ継続。
