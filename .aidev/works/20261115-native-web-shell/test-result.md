# テスト結果: native Vue画面からの日常端末操作

最新の修正head `2721b03` はterminal52 + server70 + frontend67 + browser10 = 199 unique成功、skip0。最新committed外部16入口も専用targetで成功。以下の初回151件/c2 smokeは経過記録で、最新は末尾のR1差し戻し後の結果。fresh final R2も0件で通過。

## 実行したもの
- `pnpm --dir web typecheck` / `build` — 成功。追跡distの固定HTML/JS/CSSを再生成。
- `pnpm --dir web test` — 63 passed / 0 failed / 0 skipped（model/client/keyboard/public widget）。
- `pnpm --dir web exec playwright test` — 実browser 9 passed / 0 failed / 0 skipped、42.7秒。隔離private state/port/browser、実shell/raw Python fixture。生出力はresearch/browser-nine-final.txt。
- `cargo test --locked -p sodashitsu-server` — default 53 passed / 0 failed、cfgで空のtargetは試験成功件数に含めない。生出力research/server-tests.txt。
- `cargo test --locked -p sodashitsu-server --features test-support --test auth_lifecycle` — 17 passed / 0 failed。research/server-auth-lifecycle.txt。
- `cargo check --locked --workspace --all-targets`、server全target clippy `-D warnings`、`cargo fmt -- --check` — 成功。
- T1のterminal render9/current WS codec1/integration9/実WS待機結果不明1はtest.md参照。serverの重複実行を加算しない。

## 受け入れ基準ごとの判定
- AC1: 実browser login/Cookie復帰/logout/別tab失効、Rust embedded assets/CSP/固定whitelistと未認証public取得を確認。
- AC2: 実browser create/未送信cancel/stop/cancel/start新run/delete/cancel、通常server restartで同UUID/not_runningを確認。
- AC3: 実browser Unicode/IME未確定非送信・確定1回、native選択copy/paste、history/scroll/alt、SGR下線/色の画面・受信frame、raw processへのSGR mouse/kitty修飾・event/text、狭幅390x728 gridを確認。public widget unitでもnative width/style/soft-wrap/history縮小を確認。
- AC4: browser endpoint切断→新CID/snapshot、保留入力不再送、malformed frame→入力停止/明示再接続、別tab失効、失敗起動/過大paste、6回の連続購読失敗停止を確認。
- AC5: unit/scoped/static/release/browser/正負対照/重要task local commitsまで確認。committed外部16入口smokeも成功。fresh final R2も0件で通過。
- AC-I1〜I5: 実browserのform/dialog/Enter/Escape/cancel/current server真値、focus/disabled/端末→UIshortcut、未確定IME中のshortcut非奪取、狭幅/clipboardと入力frameで確認。8番ではkeyboardだけでlogin→dialog/取消→一覧選択→ShiftPageUp履歴→終了後の全選択/copyまで通過した。9番ではordered commit barrierでbusy中の全選択/公開focus経路を確認した。

## 失敗の証跡
coding中の実browser初回/2回目失敗はresearch/browser-suite.txt、browser-suite-second.txt、browser-vt.txtに生出力を保存。D11/D12にtest観測の訂正とproduction修正を区別した。正式test工程の差し戻しはまだ発生していない。

fix-only negative→exact source/asset復元→positive（browserは両側でVue/Rust再build）の生出力とSHA JSONはresearchに保持する。

- input budget: negative-input-budget.txt / positive-input-budget.txt / input-budget-restoration.json。
- direct insertText: negative-browser-direct-text.txt / positive-browser-direct-text.txt / browser-text-restoration.json。
- wrap/history縮小: negative/positive-render-{wrap,history}.txt / 各restoration JSON。
- fit/IME shortcut/delete後focus: negative/positive-browser-{fit,ime-shortcut,delete-focus}.txt / 各restoration JSON。
- functional key/reconnect budget/input coalescing: negative/positive-{keyboard-functional,reconnect-budget,input-coalescing}.txt / 各restoration JSON。
- 初回paint/readonly操作: negative-browser-{paint-ready,readonly-keys}-isolated.txt、positive-browser-keyboard-ready.txtとbrowser-keyboard-ready-restoration.json。first positiveで別の入力job圧迫を検出した経緯はD14とinput-pressure-error-context.md/pngへ残した。
- 公開ready gate: negative/positive-browser-public-ready.txtとbrowser-public-ready-restoration.json。最初の不適切なauto-wait negativeはineffective-browser-public-ready.txtへ残した（D15）。

最初のinput budget negativeが捕まえなかった試験もineffective-input-budget-test.txtへ残し、実際の再選択→遅延reply順へ直して再確認した（D6）。

## 起動確認（smoke）
committed `c2c71908e7702472dfd8a38ef2b4f28e54ceea09` をclean external worktreeで実行し、16入口すべて成功。web依存はoffline/frozen/ignore-scriptsで76再利用・download0。root configは検証前後ともSHA256 `dbf8d1a0f1b1404fc6677840ee00f15fa34b793d748ccd86f4724341df87b71f`、exact bytes復元。external smoke終了後もtracked/untracked sourceはclean。restoration JSONも保存。

```text
smoke: 20261115-native-web-shell
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --terminal
native terminal smoke: Unicode, buffers/history, checkpoint/reset, owner/replica, complete strings, typed hints, real metrics/status and erase; finite session only
native live PTY smoke passed: Unicode/raw bytes, unique query owner, resize, backpressure/resume, idle synchronized deadline, exit/paused stop and all FD cleanup
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --web

Running 9 tests using 1 worker

(node:2079496) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/9] tests/browser.spec.ts:36:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/9] tests/browser.spec.ts:62:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/9] tests/browser.spec.ts:74:1 › network reconnect gets a new connection and never replays an old input batch
[4/9] tests/browser.spec.ts:83:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/9] tests/browser.spec.ts:92:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/9] tests/browser.spec.ts:99:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/9] tests/browser.spec.ts:134:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/9] tests/browser.spec.ts:141:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[9/9] tests/browser.spec.ts:151:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
  9 passed (42.0s)
smoke: pass (exit 0, 16 本)
```

runtime/scoped unique合格数はserver70 + terminal render9 + frontend63 + browser9 = 151。smoke内の重複実行を加算しない。正式testでの失敗/skipは0、sourceに関係しない全workspace testの無理由な二重実行は行っていない。fresh independent reviewは次工程で実施する。

## 未検証の穴（skip / 環境不足）
- 実施したfrontend63/実browser9/server70のskipは0。Chromium/Linux fixtureの検証であり、全OS/browser/実機IME/実LANの検証ではない。
- 本環境のemoji fontはDejaVu Sansへfallbackし、カニの字形は代替四角形。native文字列・幅・copyは確認した。字形はbrowser OS font依存、実機の見た目は親OS検証へ引き継ぐ。
- 画像/ファイルpaste、ask/display/forms、複雑layout、全設定、agent/remote/services等は親T6以降の別feature work。親T6全体完了とはしない。
- 正式なNode版との同条件performance比較は未実施。Cell/描画cache等の局所値で正式受入を代用しない。

## 最終review R1差し戻し後の再検証
- terminal全体52、server default53+auth17、frontend67、actual browser10がすべて成功（unique199、skip0）。Rust sourceが変わったため関連server/terminalを再実行した。
- `positive-wide-contract-all.txt`にterminal/full frontend/build/実browser10（43.6秒）の生出力、server-tests-r1-fix.txt/server-auth-r1-fix.txtにserver70の生出力。workspace全target compile、terminal/server clippy -D warnings/fmtも成功。
- frontendのwide/continuation検証だけ、producerのpartial-wide projectionだけを別々に外し、各unit/browser失敗→全source/dist bytes復元→再build/HTTP asset一致検査→全正対照に成功。rawはnegative-wide-{frontend,producer}-{unit,browser}-verified.txt、全SHAはwide-contract-restoration-verified.json。
- browser fixtureは毎回、配信JSと現在のworktreeのdistの一致を確認する。初回のroot positiveでexternal target共有由来の旧JSを検出し、D18の対応を実施。c2c7190の外部smokeはそのcommitの結果として残し、修正headは分離targetで改めて外部smokeを行う。
- 最新commit外部16入口も専用targetで成功。全browserが実HTTP JSと外部worktree distの一致を検査。fresh final R2も0件で通過。

## 修正headのcommitted外部起動確認

Root/external targetを分離して2721b03を検証。configはDBF8 SHA/exact bytesを復元しexternal source cleanを確認した。restorationはresearch/external-smoke-r1-fix-restoration.json。

```text
smoke: 20261115-native-web-shell
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --terminal
native terminal smoke: Unicode, buffers/history, checkpoint/reset, owner/replica, complete strings, typed hints, real metrics/status and erase; finite session only
native live PTY smoke passed: Unicode/raw bytes, unique query owner, resize, backpressure/resume, idle synchronized deadline, exit/paused stop and all FD cleanup
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --web

Running 10 tests using 1 worker

(node:2189766) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/10] tests/browser.spec.ts:37:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/10] tests/browser.spec.ts:63:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/10] tests/browser.spec.ts:75:1 › network reconnect gets a new connection and never replays an old input batch
[4/10] tests/browser.spec.ts:84:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/10] tests/browser.spec.ts:93:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/10] tests/browser.spec.ts:100:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/10] tests/browser.spec.ts:139:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/10] tests/browser.spec.ts:146:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[9/10] tests/browser.spec.ts:156:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[10/10] tests/browser.spec.ts:165:1 › malformed native wide-cell layout closes without rendering or ACK
  10 passed (46.4s)
smoke: pass (exit 0, 16 本)
```

## 最終判定
修正head2721b03の199unique/16外部smokeとfresh final R2（0件）で受入。R1 should1の修正差分も独立再点検済み。履歴を保持したlocal deliverへ進む。親T6全体と正式performance/OS実機は未完了のまま。
