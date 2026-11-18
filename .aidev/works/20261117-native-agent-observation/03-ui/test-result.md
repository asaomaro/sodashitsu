# 実装中の検証記録

## T1: strict DTO / current HTTP transport
- 新規28 unit（model12 + transport16）成功、vue-tsc成功。`t1-positive.log` / `t1-typecheck.log`。全変異復元後の全web回帰439成功（既存411 +新28、0 skipped）、`t1-web-regression.log`。同じ28を439へ再加算しない。
- Raw UTF8/bytes/depth/nodes/duplicate・escaped duplicate、strict root/target/agent shape、canonical nil/distinct UUID、version/time/evidence/相関、fixed matched error、actual streamed bound/reader cancel settlement、Cookie-only JSON/no-store/current epoch/late cancelを検証。入力grantやPID/path/kind/stateは要求へ追加しない。
- 20論理/22variant（相関3fieldを同一論理guardの3variantとして計上）。各1siteを変異し実Vitest transform/run→指定title FAIL/exit1を確認、finallyで全source bytes/SHA256復元。compile/transform errorやtest timeoutは陰性に数えない。原文は `negative/*.log`。
- private HOME/TMPDIR/PATH/Node26/corepack cache。最初の全回帰はprivate HOMEのbrowser cache未指定で2suite起動失敗、426 pass/13skipとなった。生出力`t1-web-initial-browser-env.log`。既存tool browser cacheをPLAYWRIGHT_BROWSERS_PATHへ明示し、同じ全回帰439/0skipへ再実行した。製品不具合/負対照/未検証としては数えない。実ユーザーのbrowser profileは使わない。
- T1 taskcheck R1 zero。actual one-promise owner、native dialog/App、実API→served DOM/IME/focus/PTY、正式外部smoke/最終reviewはT2〜T4/親へ残す。

## T2: current view owner / actual settlement
- 新規36 unit成功、vue-tsc成功（`t2-positive.log` / `t2-typecheck.log`）。T1の28と異なるowner test。明示open/refresh、one actual promise/latest intent、close/同一context再open/context5field/PJ ABA/phase/epoch/hidden/deletion/known stopped/未確認、late/admission前close、時計/5秒期限、固定error、dispose実settlementを検証した。
- 12論理/17variant。context5fieldを1論理5variant、local/server deadlineを1論理2variantとして計上。physical slot、cancel通知、dispose待機、phase/epoch publication、timer失効、期限min、authoritative close、safe error、known-stopped guard、context比較、同一context再open generationを各1site変異し、実transform/runで指定titleのFAIL/exit1を確認。全source bytes/SHA256をfinally復元し通常36+型チェックを再成功。原文`t2-negative/*.log`。
- 最初の型チェックでテスト用readonly snapshotの時刻代入を検出したため、fixture構築+fake clockで修正した。製品不具合/陰性へ計上しない。App/native dialogの実結線・ブラウザはT3以降。

## T3: native dialog / raw App publications
- web build/vue-tscと全web回帰475成功（既存411+T1 28+T2 36、0skip）。`t3-build.log` / `t3-web-regression.log` / `t3-typecheck.log`。actual embed release server build完了後、served assets一致をfixtureで毎回照合。実served DOM9シナリオ成功（`t3-browser.log`）。actual nativeコピーcodex/strict request/no input grant/推定表示/既存terminal DOM、native keyboard/Enter/Tab/ShiftTab/IME/Escape/実clipboard/paste/wheel/送信frame無し、stop/PJ/logout/切断/late/focus/期限no-poll/起点消失を確認。
- 5論理/5variantの実Vue guard変異。raw project hook、raw status hook、heading focusability、composition publication、focus fallbackを各1site変更→web build→release embed build→指定browser testのexpect FAILED/exit1を確認。finallyでsource bytes/SHAと全dist bytesを復元。原文`t3-negative/*.log`。
- heading.focus呼出だけを外す変異はnative dialog自体が見出しへfocusするためpassとなり、陰性へ計上しない（最初のrunnerはexit0/1 passedを検出して停止）。focusability属性の変異では指定testが失敗した。
- 最初のbrowser実行はfixtureのcodex-config directoryとのfile名衝突、terminalにTabを送っていた試験導線で失敗。原文`t3-browser-initial-fixture.log` / `t3-browser-keyboard-fixture.log`。private executableをprojectへ分け、既存Ctrl+Shift+M→ShiftTabでheaderへ移動する実キー導線に修正した。製品不具合/陰性へ計上しない。

## T4: served integration / related regressions（正式外部test前）
- 新規served DOMは合計12成功（T3の9を含むため重複加算しない）。actual private native executable＋PTY VT→backend inference→HTTP→readonly VueでCodex/idle/screen_idleを確認。無関係workspace publication時のsnapshot/focus/clipboard/run/terminal不変、Spaceによる明示refresh、選択対象の実削除後のclose/fallbackも成功。`t4-browser.log` / `t4-typecheck.log`。
- 関連既存DOMはwork3・files2・terminal3の8成功。`t4-work-regression.log` / `t4-files-regression.log` / `t4-terminal-regression.log`。web全475を理由なく繰り返さず、変更後の関連E2Eで確認した。unique正常検証はweb475+served12+related8=495（feature単独64unit+12browser=76、その64は475の部分集合）。
- UIの恒久入口`./scripts/smoke --agent-observation-ui`とsmokeCommands30本目を追加。64unit→web build→release embed完了→実asset一致/private server12browserを通す。正式committed外部target実行はtest工程で記録する。

## 受け入れ基準（この子の範囲）
- AC1/AC5: strict3UUID・actual認証HTTP/cancel/current epoch・相関・secret/fixed errorのT1/T2、実served要求にinput grant無しを確認。backend実所有の受入は02から継承し、この子だけで置き換えない。
- AC3/AC6: actual native foreground/VTからCodex待機・根拠を表示。unknown/unrecognized/stopped/stale/errorを旧値で埋めず、期限/推定/非権限の表示、current invalidationを確認。
- AC4: one actual promise/latest intent、settlement/close/dispose、有限DTO/期限、自動poll/retry無しをT1/T2/実browserで確認。OS worker/resource予算は02から継承。
- AC-I1〜I5: native open/close/current理由、明示refresh/Space、Tab/Enter/Escape/IME/実copy、late/別publication/起点消失/別modal focus、PTY frame無し/terminal DOM非再生成を実served DOMで確認。
- AC7: 37論理/44variant（T1 20/22＋T2 12/17＋T3 5/5）の実guard陰性とexact復元、正常回帰、重要T1〜T3独立点検zero。cross/正式外部smoke/fresh finalは進行中。

## 未検証の穴
- 03の受入はVue sliceとその実配信。core/runtimeと全12ACの最終結線は親の統合test/reviewで閉じる。他OS/正式PSS・CPU比較/実モデル・実アカウント、operator/task.prompt/desktop routing・残T8〜T13と全移行完了は未受入。

## 正式test / committed独立target smoke
- product `08b972ec761e82e4b5450f3e92620981b278915f` をtracked cleanの外部worktree `/tmp/soda-native-live-external-omw5fkrr/worktree` にcheckoutし、独立`target`で恒久`--agent-observation-ui`をaidev smoke経由で実行。64 unit+12実browser=76成功、failed0/skipped0、web build/型/embedded asset一致/private server shutdown成功。全475と76の64を重複加算しない。
- `external-ui-env.json` / `external-ui-smoke.log`。config30commandsをこの実行だけ外部UI一本に置き換え、finallyでexact bytes/SHA256（e8d17438e47395dd22ee2af34ad3524aa39b3c428475b5b3854c0a63093954f0）復元。private HOME/cwd/PATH/browser profile、tool cacheのみ明示。外部tracked cleanを確認。

## 起動確認（生出力）
```text
smoke: 20261117-native-agent-observation/03-ui
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-agent-observation に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-observation-ui

 RUN  v5.0.1 /tmp/soda-native-live-external-omw5fkrr/worktree/web

 ✓ tests/agent-observation.test.ts (12 tests) 12ms
 ✓ tests/agent-client.test.ts (36 tests) 30ms
 ✓ tests/agent-transport.test.ts (16 tests) 63ms

 Test Files  3 passed (3)
      Tests  64 passed (64)
   Start at  10:30:12
   Duration  414ms (transform 73%, tests 14%, import 12%, worker 1%)

$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
vite v8.3.0 building client environment for production...
transforming...
✓ 80 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html        0.38 kB │ gzip:   0.27 kB
dist/assets/app.css   22.98 kB │ gzip:   5.34 kB
dist/assets/app.js   669.48 kB │ gzip: 187.37 kB

[plugin builtin:vite-reporter] 
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions.codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 820ms

Running 12 tests using 1 worker

(node:834653) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/12] tests/agent-observation-integration.spec.ts:8:1 › actual native foreground and VT idle evidence reach the served readonly dialog
[2/12] tests/agent-observation-integration.spec.ts:17:1 › unrelated publication preserves snapshot focus clipboard and terminal; Space explicitly refreshes
[3/12] tests/agent-observation-integration.spec.ts:24:1 › actual selected target removal closes a delayed result and focuses an existing current action
[4/12] tests/agent-observation-ui.spec.ts:10:1 › actual served agent result is readonly inferred metadata and keeps the existing terminal
[5/12] tests/agent-observation-ui.spec.ts:18:1 › native keyboard copy IME paste and wheel remain in the dialog without PTY input
[6/12] tests/agent-observation-ui.spec.ts:25:1 › actual stop closes the view and reopening a stopped terminal performs no observation
[7/12] tests/agent-observation-ui.spec.ts:32:1 › five second expiry clears data without moving focus or polling
[8/12] tests/agent-observation-ui.spec.ts:36:1 › a missing opener restores a visible current header action
[9/12] tests/agent-observation-ui.spec.ts:47:1 › late actual reply after close never reopens or steals focus from another modal
[10/12] tests/agent-observation-ui.spec.ts:51:1 › actual project publications close a delayed view without automatically observing again
[11/12] tests/agent-observation-ui.spec.ts:55:1 › actual websocket disconnect closes the modal and reconnect does not observe
[12/12] tests/agent-observation-ui.spec.ts:58:1 › actual logout discards the delayed view and a new login does not revive it
  12 passed (19.3s)
smoke: pass (exit 0)

```

## 失敗の証跡
正式testのこのラウンドで失敗は発生していない。coding中のfixture/環境失敗原文と意図したguard陰性は上記の各logへ保存した。

## Review R1 should1の修正 / coding再検証
- 結果欄focus中の期限切れでtextareaが破棄されるshouldを受け、review→codingへ差し戻した。textareaのDOMは維持し、古いsnapshot/本文は保持せず空にする。loading/非稼働時はlabelを隠し、stale時は空欄を表示する。
- 結果欄focus→5秒失効→同一DOM/空内容/focus維持→Tab/closeの新規実browser testを追加。既存のrefresh-focus expiryも維持。browserは12から13へ、feature64+13=77、全uniqueは475+13+related8=496。
- 差分のtemplate修正だけを旧v-if配置へ戻し、web build/release embedを完了して新しい指定testを実行。expect FAILED/exit1を確認し、finallyでsource bytes/SHA256と全dist bytesをexact復元。原文`final-r1-negative/expiry-focused-result.log`。累計guardは38論理/45variant。
- 最初の正式76成功は`external-ui-r1-env.json` / `external-ui-r1-smoke.log`に別保存。修正後の正式testはcommitted独立targetでやり直す。

## 正式再test R2: artifactの検査で差し戻し
- product4d9b5f7のunit64+browser13=77は成功したが、外部tracked cleanがfalseだった。SFC template変更でscope hashが変わる生成CSSをlocal fix commitへ含め忘れていた。正式test合格にはしない。原文metadata/logは`external-ui-r2-unclean-env.json` / `external-ui-r2-unclean-smoke.log`へ別保存。
```text
$ git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --short --untracked-files=no
 M web/dist/assets/app.css
$ git -C /tmp/soda-native-live-external-omw5fkrr/worktree diff --numstat
1	1	web/dist/assets/app.css
```
- codingへ戻し、生成CSSをsource/JSと同じcommitへ含め、actual served asset一致をJSだけでなくCSSにも掛ける。外部helperもtracked clean falseをexit failureにする。最初のhelper scopeの12browser表記は古かったため、実計数[64,13]を正とし今後13へ直す。

## 正式再test R3: pass / committed sourceと全asset一致
- product c5709efe27ffa60976a027fc96c5ea97aae2bf84、committed独立worktree/独立targetで恒久UI smokeを再実行。64unit+13actual browser=77pass/0failed/0skip。JSとCSS両asset一致、private server終了、web/typecheck/releasebuild成功。external tracked clean=true、config exact復元=true。最新metadataはexternal-ui-env.json、原文external-ui-smoke.log。475全回帰と8関連E2Eはproductの他部分不変として継承し、理由なく全体を再実行しない。

```text
smoke: 20261117-native-agent-observation/03-ui
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-agent-observation に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-observation-ui

 RUN  v5.0.1 /tmp/soda-native-live-external-omw5fkrr/worktree/web

 ✓ tests/agent-observation.test.ts (12 tests) 12ms
 ✓ tests/agent-client.test.ts (36 tests) 65ms
 ✓ tests/agent-transport.test.ts (16 tests) 77ms

 Test Files  3 passed (3)
      Tests  64 passed (64)
   Start at  10:42:27
   Duration  358ms (transform 62%, tests 22%, import 15%, worker 1%)

$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
vite v8.3.0 building client environment for production...
transforming...
✓ 80 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html        0.38 kB │ gzip:   0.27 kB
dist/assets/app.css   22.98 kB │ gzip:   5.34 kB
dist/assets/app.js   669.54 kB │ gzip: 187.39 kB

[plugin builtin:vite-reporter] 
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions.codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 870ms

Running 13 tests using 1 worker

(node:888088) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/13] tests/agent-observation-integration.spec.ts:8:1 › actual native foreground and VT idle evidence reach the served readonly dialog
[2/13] tests/agent-observation-integration.spec.ts:17:1 › unrelated publication preserves snapshot focus clipboard and terminal; Space explicitly refreshes
[3/13] tests/agent-observation-integration.spec.ts:24:1 › actual selected target removal closes a delayed result and focuses an existing current action
[4/13] tests/agent-observation-ui.spec.ts:10:1 › actual served agent result is readonly inferred metadata and keeps the existing terminal
[5/13] tests/agent-observation-ui.spec.ts:18:1 › native keyboard copy IME paste and wheel remain in the dialog without PTY input
[6/13] tests/agent-observation-ui.spec.ts:25:1 › actual stop closes the view and reopening a stopped terminal performs no observation
[7/13] tests/agent-observation-ui.spec.ts:32:1 › five second expiry clears data without moving focus or polling
[8/13] tests/agent-observation-ui.spec.ts:36:1 › a missing opener restores a visible current header action
[9/13] tests/agent-observation-ui.spec.ts:47:1 › late actual reply after close never reopens or steals focus from another modal
[10/13] tests/agent-observation-ui.spec.ts:51:1 › actual project publications close a delayed view without automatically observing again
[11/13] tests/agent-observation-ui.spec.ts:55:1 › actual websocket disconnect closes the modal and reconnect does not observe
[12/13] tests/agent-observation-ui.spec.ts:58:1 › actual logout discards the delayed view and a new login does not revive it
[13/13] tests/agent-observation-ui.spec.ts:62:1 › expiry preserves the focused result element while clearing its stale contents
  13 passed (19.1s)
smoke: pass (exit 0)

```
