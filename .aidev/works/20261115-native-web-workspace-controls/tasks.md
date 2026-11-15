# タスク: Webタブ・ペイン操作

## 分割判定
単一current UI契約で12程度のproduct files。中規模なのでsubtask化せず3task直列。rootが実装/一次照合、独立contextは点検のみ。T1/T2は重要taskcheck、試験・文書のみT3はcross/fresh final。

- [x] T1: typed構造操作/応答検証と単発HTTP client、失敗/epoch/再送なしのunit
  対象: `web/src/workspace.ts`（追加）, `client.ts::http/requireReady/create`, `web/tests/workspace.test.ts`（追加）, `client.test.ts::fixture`; research A1/A3。最終review修正では `crates/domain/src/operations.rs::CloseTab` / domain tests / server topology Error写像・実試験 / Client.refreshState を追加対象（D13）
  依存: なし
  AC: AC2, AC3, AC4, AC5, AC6
  点検: 公開protocol/通信所有のためtaskcheck。検証後local commit。
- [x] T2: 手動確定tabとpane選択、Root dialog/accepted promise/focus/操作を結線しcompiled assetsを更新
  対象: `web/src/components/WorkspaceTabs.vue`（追加）, `App.vue::{choose,openModal,confirm}`, `TerminalPane.vue::apply`, `style.css`, `web/dist`, `web/tests/browser.spec.ts`（基本導線追加）; research A2/A3
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  点検: 選択/取消/非同期focus/操作routingのためtaskcheck。build/typecheck/基本実browser後local commit。
- [x] T3: 実browserの遅延/取消/選択変更/破損応答/keyboard/mobileを拡充し利用手順/親進捗を同期
  対象: `web/tests/browser.spec.ts::fixture/frames/state`, `docs/web.md`, `docs/migration/progress.md`, 親tasks, aidev受入記録; research A3/A4
  依存: T2
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  点検: 試験/文書のみでcrossへ集約。検証後local commit、committed外部smoke。

## テスト方針
- unit: exact outcome fields/UUID/true marker、結果ID衝突、single POST、bad request/epoch切断/再送なし。現在の選択/input queueを変えない。
- actual browser: tab/paneDOMと実terminal出力、manual arrows/Enter/Home/End・dialog Tab/Escape、初期/復帰focus、取消構造不変、rename/move/close/最後の空session、390px横overflowなし。
- 遅延replyをHTTPで保留し、送信後close/別選択/別focus/失敗/対象消失時のpending/focus/通知とbrowser要求回数を検証。
- browserでできた判定はDOM/実配信frame/ブラウザ要求で行う。server HTTPは構造/PTY状態の補助。current asset bytesを起動ごと照合。
- 全unit/typecheck/build、必要なRust release再build、全browserとcommitted外部17smoke（target非共有）。新回帰修正はfix-only負対照→exact SHA復元→positive再build。
- 最後にcross/test/fresh final/local deliver。親全task完了までpush/PRしない。未実装空間同時表示を受入済としない。
