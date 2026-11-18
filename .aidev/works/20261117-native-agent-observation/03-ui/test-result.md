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
