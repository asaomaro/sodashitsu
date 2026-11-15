# 検証記録: 継続端末

## T1
継続long testはreleaseで64MiB超/100万feed超/7万resize-contextを正常処理しprivate journal0とhistory上限を確認。byte全分割/invalid/metadata/resize/context/OwnerReplica/sync期限/queuePoisoned/cell64上限の6試験成功。finite既存integrationとlib回帰、Cell16/Arc/COW/Drop/unwind所有9試験成功。compiler/clippy成功。raw t1-*参照。

同cell無制限combiningの既存不具合はguardだけrevert→再build試験exit101→exact bytes/hash復元→再build試験exit0を確認。negative-combining.txt/t1-positive-combining.txt/combining-restoration.json。他build/reviewer/編集と重ねていない。

## T2
未使用fd_adoption/live_handoffのcurrent宣言/全producerを削除。unsupported feature-mode4試験成功。残りnative parser/metadata10試験も成功、terminal合計42 unique/Cell所有9/PTY unsupported4 = 55 unique。releaseの新規PTY4回（正常3/paused停止1）でquery3種/Unicode・invalid回復/resize/266240byte bulkのpause-resume/idle同期期限/exit23/FD不変を確認。全consumer check/clippy/fmtとrelease --terminal成功。--terminal入口内にlive probeを接続したためsmokeconfigは15入口のまま、新表面を未起動にしていない。正式性能や製品server結線を完了扱いしない。

## 受け入れ基準の判定
- AC1: pass — release long試験、64MiB超/100万feed超/7万resize/context、privatejournal0/history有限。
- AC2: pass — raw bytes全分割/invalid/parser/metadata/resize/context/role/sync期限、finite回帰。
- AC3: pass — production実PTY probe normal3/pausedstop1、query/resize/Unicode/逆圧/idle期限/FD。
- AC4: pass — current引継ぎ能力宣言削除、unsupportedfeature4/allconsumerstatic成功。
- AC5: pass — local taskcommits、重要taskcheck/crossゼロ、外部committed15smoke成功。fresh finalへ。

## 起動確認
```text
smoke: 20261115-native-live-terminal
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
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite
smoke: pass (exit 0, 15 本)
```
committed d733436、config exact復元はexternal-smoke-env.json。

## 失敗の証跡
fix-only negative guardrevert→rebuild:
```text
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.89s
     Running tests/live.rs (target/debug/build/sodashitsu-terminal/9d00c36ce750f21f/out/live-9d00c36ce750f21f)

running 1 test
test unbounded_combining_content_is_rejected_and_poison_is_sticky_for_all_roles ... FAILED

failures:

---- unbounded_combining_content_is_rejected_and_poison_is_sticky_for_all_roles stdout ----

thread 'unbounded_combining_content_is_rejected_and_poison_is_sticky_for_all_roles' (1252889) panicked at crates/terminal/tests/live.rs:145:9:
assertion `left == right` failed
  left: Ok(())
 right: Err(Poisoned)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    unbounded_combining_content_is_rejected_and_poison_is_sticky_for_all_roles

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-terminal --test live`
```
exact復元後の再build正はt1-positive-combining.txt、hashはcombining-restoration.json。

## 未検証の穴
製品serverのPTY/domain mutation/保存再接続/Vue、他OS/実機、正式RSS/PSS性能は親後続。Pythonはfixtureのみ。画像/clipboard/IME全対応を本leafの成功から推定しない。
