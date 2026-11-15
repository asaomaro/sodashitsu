# テスト結果: nativeワークスペース操作

## 実行したもの
- `cargo test --locked -p sodashitsu-domain`: 15 passed、0 failed/skip。新操作5シナリオ、既存schema10。
- `cargo test --locked -p sodashitsu-server`: 59 passed、0 failed/skip。
- `cargo test --locked -p sodashitsu-server --no-default-features --features test-support`: 26 passed。defaultと重なる9を除き17unique追加。サーバ合計76unique、domain込み91unique。
- domain/server all-target clippy `-D warnings`、workspace all-target check、`cargo fmt -- --check` 成功。
- serverの生出力はresearch/server-default.txt/server-auth.txt、全consumer静的検査はresearch/workspace-check.txt。
- `aidev coverage --strict`: AC6/6、design6/6、tasks6/6、gap0。

## 受け入れ基準ごとの判定
- AC1: pass。実3paneへ個別raw入力→各terminal titleを独立観測。タブ生成/右下分割と新UUIDを確認。
- AC2: pass。不正JSON shape/type/UUID/ratio/path/Origin/body、存在しないprogram/対象、configured64pane上限で構造不変。保存CAS障害では追加childを/proc終了まで確認し候補通知なし。
- AC3: pass。nested splitの中間葉削除で外側split UUID/比率・兄弟paneを維持し、対象PIDだけ回収。tab/最後のworkspace cascade、空sessionを確認。
- AC4: pass。domain試験のrelative anchor/焦点/zoom/名称/比率/深さ/NUL/予算と実HTTP操作。背景closeで他tabのfocus不変、同時addで両方の端末が残る。
- AC5: pass。実API状態と保存bytesのJSON・WS state_changed一致。同state通常再起動で同UUID/構造/not_running、明示startで別run。save pause中add/close caller abort後も完了、save失敗は公開せずfault、close対象は回収済という実態を維持。
- AC6: 実装検証とtaskcheck T1/T2/crossはいずれも0件。committed外部17smoke成功、fresh final R1指摘0件。local task commitsは0ce1cc8/d18d2c3/1a6056c、local deliver記録を最後のcommitへ含める。

## 失敗の証跡
test工程の現ラウンドでは失敗なし。coding段階で新たな保存失敗試験に「正常shutdownでcomplete」の期待を書いたが、既存faultはPersistenceを返すため期待値を訂正した（D5）。当時の生出力:

```text
thread 'runtime::panes::hub::topology::tests::failed_add_save_reaps_spawn_without_publishing_candidate' (2298692) panicked at crates/server/src/runtime/panes/topology.rs:325:41:
called `Result::unwrap()` on an `Err` value: Persistence
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'runtime::panes::hub::topology::tests::failed_close_save_does_not_publish_deleted_structure' (2298693) panicked at crates/server/src/runtime/panes/topology.rs:382:41:
called `Result::unwrap()` on an `Err` value: Persistence
test runtime::panes::hub::topology::tests::failed_add_save_reaps_spawn_without_publishing_candidate ... FAILED
test runtime::panes::hub::topology::tests::failed_close_save_does_not_publish_deleted_structure ... FAILED
test runtime::panes::hub::topology::tests::accepted_add_and_close_survive_callers_cancelled_while_saving ... ok
```

新機能の試験であり既存不具合の修正/回帰試験の追加ではない。実装からclone/CAS/実PTYを除いた代用品は使わず、現実のfixture副作用を観測した。

## 起動確認（smoke）
committed 1a6056cの隔離外部worktree/専用Cargo targetで17入口すべてpass。既存browser10件も成功し、このleafのdomain/server91uniqueと合わせ101uniqueを確認（外部topology3件は既存integrationのrelease再検証で重複計上しない）。config exact SHA復元、external tracked/untracked clean、rootとtarget非共有はresearch/external-env.json。

```text
smoke: 20261115-native-workspace-operations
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

(node:2319804) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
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
  10 passed (44.4s)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --topology

running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.05s

smoke: pass (exit 0, 17 本)
```

## 未検証の穴（skip / 環境不足）
- 本leafはbackendのみ。Vueタブバー/空間分割/画像ペースト等は親T6の後続、受入済とはしない。
- Linux隔離fixture。3OS実機、desktop、formal PSS/CPU/latency比較・配布は親T10/T11以降。
- Node互換/初回移行を実装していない。人間レビュー未実施、全親task完了までpush/PR無し。
