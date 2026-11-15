# 検証記録: 拡張サーバランタイム

## coding T1
- empty登録/現在snapshot、取消後future完走、owner abortのIO/lease所有、10秒shutdown期限後の回収、extension失敗時auth停止を検証。30 lib tests成功後にauth失敗observer試験を加え、当該caseも成功。最終全数は後続で集約する。
- 初回試験resolverの戻り型compile errorはt1-first-compile.txtに保存し、実traitのPrepareErrorへ訂正。T1時点の管理API未接続dead_code warningはT2の接続で解消する。
- negative-t1.pyは本体の当該修正だけを戻し、cargo testで再buildして実行、finallyで元bytes/SHAを確認して復元、再build後の正対照を実行する。abort-lease、accepted-future、auth-cleanupの全3caseで負対照失敗・正対照成功。
- auth-cleanup初版負対照は通ったため採用せず、observerを保持してHealth::Stoppedを直接検証するcaseへ強化（D5）。初版成功ログもauth-cleanup-negative-initial-passed.txtへ保存。これは回帰識別に不十分だった試験の証跡。

## 失敗の証跡
原出力は本workの*-negative.txt / t1-first-compile.txtを無加工保存。test工程開始後も本節と原ファイルを維持する。

## 起動確認（smoke）
committed外部worktreeでtest工程時に実施予定。

## 未検証の穴
現時点T2/T3未実装。正式性能・3OS・設定/承認UI・配布・業務サービスはこのleafの完了を意味しない。

## coding T2
- 現在のHTTP一覧/log/reload/restartを接続。実HTTP認証・ログアウト後拒否・Host/Origin/query・空body/8KiB・JSON/unknown/duplicate fields・key限界・不正current登録の診断と原bytes保全、修正後の問題解消を1統合caseで検証成功（t2-http.txt）。
- 初回はassert_eqの診断文字列のcompile errorを訂正。原ログt2-http-first-compile.txtに保存。
- 実controllerのblocking launchを保留し8件受付を満たす→9件目Busy→受付済みの1資格情報をLogout→解除後dequeueでUnauthorized、他7件は成功。2秒cleanup/reap含め成功（t2-queue.txt）。
- T1の一時dead_code warningsはHTTP接続で解消。

## coding T3
- 明示test-support/envでRust/nativeとNodeの実peerを用いた4統合caseが成功。hello/features/panes/unsupported、実URL/cwd/HOME、pane追加/削除、HTTP切断後restart完了と非対象run不変、current登録追加/変更/削除、旧PID回収、server再起動、200行log上限とspawn失敗の分離、project pending/承認/root scope/承認失効時reapを検証。
- 初版の括弧compile error、state envelope誤認によるtimeout、設計通りBusyに遭遇したHTTP正常系の失敗は原ログを保存。製品契約を変えず試験を訂正（D6–D8）。
- clippy初版は新試験helperのcollapsible_ifを指摘。原ログを保存し、同じ条件をlet-chainへ整形。最終結果を以下へ追加する。

## 最終root検証（coding完了時）
- `SODA_TEST_EXTENSION_BIN=... cargo test -p sodashitsu-server --features test-support`: **90 passed / 0 failed / 0 skipped**。32 lib +17 auth lifecycle+6 auth values+1 binary args+4 extension HTTP/real peers+6 panes+7 runtime+9 terminal stream+4 TLS+4 topology。raw `final-server-90.txt`。同一caseの途中実行を加算しない。
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: pass、raw final-clippy.txt。
- `cargo fmt -- --check` / `git diff --check`: pass。
- Vue sourceは変更していない。既存27browserは外部committed worktreeのsmokeで実行し、rootでは二重実行しない。

## cross修正の回帰検証
- D9: 設定だけを変更してlogを50回pollしてもrunが不変、明示reload後だけ置換する実Rust peer caseを追加。Logでpublishする条件へ戻して実buildすると失敗、元bytes/SHAを厳密復元して再build後成功（log-observation-negative/positive.txt）。
- D10: 非UTF8 OS state path下の不正current登録も診断JSONを返し、原設定を保つ。PathBuf直接serializeへ戻して実buildするとpanic/失敗、元bytes/SHAを厳密復元して再build後成功（non-utf8-diagnostic-negative/positive.txt）。
- negative-t3.pyに再現手順を保存。試験中は他のbuild/edit/reviewerを動かさず直列実施。修正後の6 extension統合case成功。製品を変更したため最終server全体/静的検証を再実行する。

## cross修正後の最終root検証
- `cargo test -p sodashitsu-server --features test-support`（明示native fixture/env）: **92 passed / 0 failed / 0 skipped**、raw final-server-92.txt。前の90case＋Log副作用と非UTF8診断の2case。前の実行を重複加算しない。
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` / `cargo fmt -- --check` / `git diff --check`: pass（raw final-clippy-r3.txt）。この後は製品変更がなければroot全体を二重実行しない。

## test工程の外部検証preflight
最初のdriver呼出はrootが指定したfull commit IDの誤りを一致assertで検出。config書換え・build・smoke開始前に停止した。`git rev-parse HEAD`の実値`95bb45cf2c547e8d14a1e15e2867c57b05a2d4d9`で訂正して実行。製品変更は行っていない。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.aidev/works/20261115-native-extension-runtime/external-smoke-driver.py", line 10, in <module>
    assert git(external,'rev-parse','HEAD')==head==git(root,'rev-parse','HEAD')
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
```

## test工程の最終判定
**119 unique passed / 0 failed / 0 skipped** = Rust server92 + browser27。外部で再実行した同じserver extension6/topology4や途中の同一caseを足し直さない。恒久smokeは18入口すべてpass。

- AC1: pass — 実Rust/Nodeのhello/requests/results/run識別。
- AC2: pass — 空登録child0、不正current原bytes保全・診断、project未承認pending/非起動。
- AC3: pass — 実pane追加/削除、project root内だけのsnapshot、実装2要求のみ広告。
- AC4: pass — 認証/失効/Host/Origin/body/strict JSON/key、一覧/log/reload/restart。
- AC5: pass — 登録追加/全内容変更/削除、対象restartと非対象run不変、busy明示。
- AC6: pass — accepted HTTP取消後restart、dequeue失効検査、abort/IO/lease・期限後回収とエラー報告。
- AC7: tests/smoke pass、fresh final reviewへ進む。

## 起動確認（committed外部worktree）
HEAD `95bb45cf2c547e8d14a1e15e2867c57b05a2d4d9`、外部専用targetでbuild。Vueは外部で再build、browser fixtureがGET /assets/app.jsをそのworktreeのdist bytesと照合する。config SHA `e81be1478d2a566b960a7ab1c264ffb3f2fad024eb68104cd93ca77200a50aa7`はfinallyで厳密復元、外部HEAD不変・tracked/untracked clean。external-env.json / external-web-build.txt参照。

```text
smoke: 20261115-native-extension-runtime
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --terminal
native terminal smoke: Unicode, buffers/history, checkpoint/reset, owner/replica, complete strings, typed hints, real metrics/status and erase; finite session only
native live PTY smoke passed: Unicode/raw bytes, unique query owner, resize, backpressure/resume, idle synchronized deadline, exit/paused stop and all FD cleanup
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --extensions

running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.59s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --web

Running 27 tests using 1 worker

(node:3112150) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/27] tests/browser.spec.ts:40:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/27] tests/browser.spec.ts:66:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/27] tests/browser.spec.ts:78:1 › network reconnect gets a new connection and never replays an old input batch
[4/27] tests/browser.spec.ts:87:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/27] tests/browser.spec.ts:96:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/27] tests/browser.spec.ts:103:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/27] tests/browser.spec.ts:142:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/27] tests/browser.spec.ts:149:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[9/27] tests/browser.spec.ts:159:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[10/27] tests/browser.spec.ts:168:1 › malformed native wide-cell layout closes without rendering or ACK
[11/27] tests/browser.spec.ts:177:1 › workspace tabs add, split, name, reorder and close real panes
[12/27] tests/browser.spec.ts:199:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[13/27] tests/browser.spec.ts:212:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[14/27] tests/browser.spec.ts:223:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[15/27] tests/browser.spec.ts:237:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[16/27] tests/browser.spec.ts:250:1 › a failed late reply keeps a different tab focus and never resends an accepted add
[17/27] tests/browser.spec.ts:259:1 › closing a tab rechecks a changed confirmation set before sending any close
[18/27] tests/browser.spec.ts:270:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
[19/27] tests/browser.spec.ts:284:1 › a delayed native close event cannot clear a newly reopened confirmation
[20/27] tests/browser.spec.ts:292:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes
[21/27] tests/browser.spec.ts:334:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
[22/27] tests/browser.spec.ts:383:1 › a delayed pane status and first paint preserve a newer keyboard focus on an inactive tab
[23/27] tests/browser.spec.ts:396:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe
[24/27] tests/browser.spec.ts:418:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
[25/27] tests/browser.spec.ts:442:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab
[26/27] tests/browser.spec.ts:454:1 › closing the selected pane retains the surviving terminal widget and its input ownership
[27/27] tests/browser.spec.ts:466:1 › an accepted resize reports its original pane and run after switching tabs
  27 passed (2.1m)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --topology

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.01s

smoke: pass (exit 0, 18 本)
```

## 最終的な未検証の穴 / 残scope
本leafの受入試験にskipはない。正式PSS/CPU/遅延比較、他OS、設定編集・承認UI・current package・業務サービスと拡張Vue/TUI画面は親T7/T8/T9/T13とT11の後続。全製品移植の完了ではない。途中push/PR/実ユーザーstate操作はしていない。

AC7: pass — fresh final R1指摘0件。全受入7項目がpass、正式性能/他OS/親全機能は未完了のまま。
