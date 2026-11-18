# 親統合test: actual担当観測の全結線

## 子の受入と結合の穴
- 01-core review済み:73 unique（Core34/PTY39）、正式76 executionsのうちunsupported3はfeature variant重複。42論理43variantの実guard陰性、actual example/process1。actual caller/HTTP/DOMの穴は02/03へ継承。
- 02-runtime review済み:全server397、正式94 executionsはその部分集合、actual cookie/PTY/VT/stop/restart/shutdown process1。42論理46variant。Vue/interactionの穴は03へ継承。
- 03-ui review済み:全web475（既存411+new64）、actual served13、related8DOM。正式committed独立targetは64unit+13browser77成功。38論理45variant。fresh final should1の期限後textarea focusとT4CSS artifactは修正・再正式test・再review済み。親の全結線の穴だけをここで閉じる。
- 合計guardは122論理134variant。各実変異/build/指定FAILED/非zero/exact復元の原文は各子logへ辿れる。compile/runner失敗や同じfixture/variantの再実行を件数へ足さない。

## 親追加の正常結合
- `agent-observation-family.spec.ts`1成功、型成功（integration-browser.log / integration-typecheck.log）。実native-copy codex/VT待機→readonly current API/DOM、UI停止/新run→新担当、実server終了/通常保存/restart→同workspace/pane/非稼働・再open no IO、旧run409、新実run/担当UUID非再利用を確認した。
- 子の同じ13browserを親新規1へ再加算しない。現在agent browserは14。既存回帰のうちunit/server397+core73+web475、agentDOM14+relatedDOM8、example/runtime process2の既に実行したunique和は969（このfamilyの検証unionであり製品全体の全test数ではない）。

## 全12ACの結線
- AC1: coreのowned probe、runtime actual caller/run/Hub/Source/final採用、HTTP strict actual cookie、Vue3UUID/epoch/currentを全段で照合。任意PID/pathを要求しない。
- AC2: private PTY/前面/実世代/exec/ABA/削除は01/02の実fixture、停止→新run→通常server restart→同workspace/pane/旧run拒否/担当UUID非再利用は親追加DOM。
- AC3: Claude/Codexのactive-screen正負は01、actual owner画面は02、native foreground/VT Codex待機の根拠がactual API/served Vueへ届くことは03と親で検証。実モデルや準備完了/入力許可とはしない。
- AC4: bounded proc/screen/global admission2/1run/8starts秒/250ms/1秒協調期限と実IO lease/stop/shutdownの保持は01/02。UI one actual promise/latest intent/cancel settlement/5秒期限no pollは03。実server終了のjoinは親でも確認。
- AC5: strict bounded DTO/3UUID/fixed errors/no raw secret/argv/screen/PID/旧aliasを01/02/03で照合。推定を権限へ変換しない。
- AC6: served current dialog/explicit open-refresh/current context/unknown-stale/期限/late/phase/PJ/stop/削除/別publication/terminal非再生成を03。親のrestart結線でも実表示を確認。
- AC-I1/I2: 明示open/close/current理由/更新/Space、停止中noIO、再接続/restartで勝手に観測しない。03/親DOM。
- AC-I3/I4/I5: native Tab/Enter/Escape/IME/actual copy、late/別modal/別publication/起点消失/期限後結果focus、PTY frame無し/同一terminalを03で確認。
- AC7: 各子taskcheck/cross/fresh finalと修正再点検、guard陰性/正常回帰/子のcommitted独立smokeを継承。親cross/正式外部test/fresh finalは進行中。

## 失敗の証跡
この親統合ラウンドでは失敗は発生していない。子の失敗/修正/原文は各子test-result/reviewに記録済み。

## 未検証の穴
Linux private fixtureのreadonly担当観測だけ。他OS/正式PSS・CPU/実モデル・実アカウント、CLI/TUI/desktop/control/operator/task.prompt/hooks/fork/会話/usage/graph/残T8〜T13は上位へ残す。Node引継ぎ/互換reader/本体converterは追加しない。親単独taskcheckやcodingの架空記録は作らない。

## 正式親test / committed独立target
- product ef5aab17703f4852489cb4b5042c0d7bd632e530。tracked clean外部worktree `/tmp/soda-native-live-external-omw5fkrr/worktree` / 独立targetで`aidev smoke`経由の恒久UIと同一binaryのactual runtime process smokeを実行。64unit+14browser=78、実runtime process1を合わせ79成功/0failed/0skip。正常union969へ重複加算しない。
- `external-family-env.json` / `external-family-smoke.log`。web型/build/releaseembed、実JS/CSS asset一致、通常restartと終了所有を確認。config30commandsをこの実行だけ外部結合一本へ置換し、finallyでbytes/SHA256 e8d17438e47395dd22ee2af34ad3524aa39b3c428475b5b3854c0a63093954f0完全復元。external tracked clean=true。
- `git diff --quiet 991be44 HEAD -- crates` exit0をRootが確認した。Rust productは02正式全397成功以降不変で、全体Rust/core回帰の重複実行を避けた。

## 起動確認（生出力）
```text
smoke: 20261117-native-agent-observation
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-observation-ui && python3 scripts/smoke_agent_observation_runtime.py /tmp/soda-native-live-external-omw5fkrr/worktree/target/release/soda

 RUN  v5.0.1 /tmp/soda-native-live-external-omw5fkrr/worktree/web

 ✓ tests/agent-observation.test.ts (12 tests) 12ms
 ✓ tests/agent-client.test.ts (36 tests) 27ms
 ✓ tests/agent-transport.test.ts (16 tests) 40ms

 Test Files  3 passed (3)
      Tests  64 passed (64)
   Start at  10:50:14
   Duration  308ms (transform 73%, tests 13%, import 12%, worker 2%)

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
✓ built in 881ms

Running 14 tests using 1 worker

(node:903168) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/14] tests/agent-observation-family.spec.ts:7:1 › family stop new run and native server restart retain workspace IDs without reusing a former agent
[2/14] tests/agent-observation-integration.spec.ts:8:1 › actual native foreground and VT idle evidence reach the served readonly dialog
[3/14] tests/agent-observation-integration.spec.ts:17:1 › unrelated publication preserves snapshot focus clipboard and terminal; Space explicitly refreshes
[4/14] tests/agent-observation-integration.spec.ts:24:1 › actual selected target removal closes a delayed result and focuses an existing current action
[5/14] tests/agent-observation-ui.spec.ts:10:1 › actual served agent result is readonly inferred metadata and keeps the existing terminal
[6/14] tests/agent-observation-ui.spec.ts:18:1 › native keyboard copy IME paste and wheel remain in the dialog without PTY input
[7/14] tests/agent-observation-ui.spec.ts:25:1 › actual stop closes the view and reopening a stopped terminal performs no observation
[8/14] tests/agent-observation-ui.spec.ts:32:1 › five second expiry clears data without moving focus or polling
[9/14] tests/agent-observation-ui.spec.ts:36:1 › a missing opener restores a visible current header action
[10/14] tests/agent-observation-ui.spec.ts:47:1 › late actual reply after close never reopens or steals focus from another modal
[11/14] tests/agent-observation-ui.spec.ts:51:1 › actual project publications close a delayed view without automatically observing again
[12/14] tests/agent-observation-ui.spec.ts:55:1 › actual websocket disconnect closes the modal and reconnect does not observe
[13/14] tests/agent-observation-ui.spec.ts:58:1 › actual logout discards the delayed view and a new login does not revive it
[14/14] tests/agent-observation-ui.spec.ts:62:1 › expiry preserves the focused result element while clearing its stale contents
  14 passed (24.7s)
native agent runtime smoke passed: actual cookie/owned PTY/VT, bounded private DTO, fixed errors, stop/restart and joined shutdown
smoke: pass (exit 0)

```

全12ACは子の個別証拠と上記の親全結線でpass。最終独立reviewとdeliverは次工程。未検証OS/正式性能/残機能の穴は上位へそのまま残す。
