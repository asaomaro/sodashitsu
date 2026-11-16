# テスト結果: current Vue display consumer

## 実行したもの
- `pnpm --dir web test`: 256 passed / 0 failed / 0 skipped（formal-unit.log）。既存protocol/PTYを含む全16単体ファイル。再実行は件数へ重複加算しない。
- `display-ui.spec.ts`: 固有28件成功。T6の26件（t6-browser.log）＋T7 operation-ID回帰1件（t7-policy-waiter.log）＋T9 disclosure回帰1件（t9-browser.log）。別worktreeでは重要4件を再確認、重複加算しない。
- Rust SDK30/Node SDK43、実NDJSON peerでRust/Node example各1: 固有75件成功（t7-rust-sdk.log/t7-node-sdk.log/t7-examples.log）。SDK例試験は認可/描画の全結合ではない。
- typecheck/Vue build/native release build成功。全体で固有359件。filteredのskipは受入対象から除外、失敗が必要な負対照はpassedへ加算しない。
- T1〜T7/T9の保護変異とexact復元は各t*-negative*.log/JSON、beforefix回帰はt*-before-fix*.log。taskcheck/crossの指摘はreview.md。

## 受け入れ基準ごとの判定
- AC3/AC4/AC6/AC-I1: consumer単独pass。厳密DTO/専用frame/表示・開閉/有界owner、ローカル開閉の作者版更新からの分離を単体と実DOMで確認。
- AC5/AC-I2: consumer単独pass。epoch/版/取消/accepted intentの保持・結果のみ観測・設定確認世代と実effect表示を確認。
- AC-I3/AC-I4/AC-I5: consumer単独pass。trusted gesture/Escape/Tab/親DOM focus/cooldown、設定dialog境界、header/狭幅/terminal部品維持を確認。fixtureによる入力境界はactual PTY/serverの受入と区別。
- AC1/AC7/AC8: SDK現在通知・例・手順・親実結合の入口準備までpass。Rust/Node SDK→native authority→served Vue全結合3件と恒久22smoke/既存全browserの受入は親T5へ保留。

## 失敗の証跡
formal testラウンドでは失敗なし。coding中の実beforefixと負対照は上記rawファイルに保存。ビルド時の一度のpackage指定誤り`-p soda`は`-p sodashitsu-server --bin soda`へ修正して完了し、製品障害ではない。

## 起動確認（smoke）
独立committed worktree /tmp/soda-native-live-external-omw5fkrr/worktree @3b91e0d、独立targetでVue/nativeを再build。fake transport consumer契約と実固定frame配信を検証。新恒久22コマンドは親統合で一度実行し、子scope用一時configはSHA/bytes完全復元済み（external-smoke-env.json）。raw:

```
smoke: 20261116-native-extension-display/04-ui
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-extension-display に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree/web && pnpm typecheck
$ vue-tsc --noEmit
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree/web && pnpm exec playwright test display-ui.spec.ts --grep 'static panel and band|native disclosure|author updates retain|policy result waiter'

Running 4 tests using 1 worker

(node:3120571) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/4] tests/display-ui.spec.ts:23:1 › static panel and band preserve the terminal widget and focus through metadata and body changes
[2/4] tests/display-ui.spec.ts:37:1 › native disclosure closes the frame and reopening reads the current body without optimistic dismiss
[3/4] tests/display-ui.spec.ts:230:1 › policy result waiter observes the new operation among identical older saved preferences
[4/4] tests/display-ui.spec.ts:237:1 › author updates retain local disclosure and fetch the latest body only when explicitly opened
  4 passed (5.0s)
smoke: pass (exit 0, 2 本)
```

## 未検証の穴（skip / 環境不足）
- 実SDK/native grants/served Vue全結合3件、全22smoke、全browser: 親T5が実行する凍結済み結合検証。子は意図的に全結合を受入しない。
- 他OS/正式PSS・CPU・latency/高度配置/CLI・TUI/残りのnative移植: 上位native workで未完了。任意scriptのhard CPU/heap sandboxを保証しない。

## 親統合からの差し戻し / T10再検証
親初回の実browser100件は98pass/2fail。該当するblocked PTY回収の生出力は親test-result.mdとexternal-full-smoke.logに保存、親test sent_back→04 review/test/codingを逆順unapproveし修正した。

新4単独回帰は変更前全FAILED（t10-before-fix.log）。display送信tail解放guardだけを旧動作へ戻す負対照も4FAILED（t10-negative.log）、元source SHA/bytes完全復元（t10-negative-restoration.json）。全体Promiseに段階を加える初案では既存state通知順1件FAILED（t10-positive.log）したため、非displayの旧継続順を維持して修正し関連78件成功（t10-positive-restored-order.log）。

最終Client差分で全単体260passed/0failed/0skip（t10-full-unit.log）、typecheck含むVue build/native release build成功、既存実browser2回帰とも成功（t10-browser.log）。既成功UI28/SDK+例75と合わせ、この子の再受入は固有365件（260+28+75+修正した親由来2）。先の359件に再実行分を重複加算しない。displayの5秒timeout/epoch/同期receipt apply、全体32保留/80ms送信を維持した。

再開後のsmoke結果はt10-external-smoke.log/env.json。親の恒久22入口の統合受入は引き続き保留（不変更の既成功16入口を再利用し、web以後6入口を新committed製品で再検証）。

### T10 committed外部起動確認 raw
```text
smoke: 20261116-native-extension-display/04-ui
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-extension-display に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree/web && pnpm typecheck
$ vue-tsc --noEmit
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree/web && pnpm exec playwright test browser.spec.ts --grep 'hidden status HTTP read aborts'

Running 1 test using 1 worker

(node:3178928) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:364:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe
  1 passed (3.8s)
smoke: pass (exit 0, 2 本)
```
