# テスト結果: native端末の継続配信と再接続

## 実行したもの
- terminal scoped/full: 50 passed / 0 failed（T1の新render8 + 既存42、重複計上なし）。
- owned kernel stamp3/Cell所有9: 12 passed / 0 failed。Cell16byte、logical serde/clone/全mutable path、新identity/last drop/COWを確認。
- server default/scopedとauth_lifecycle(test-support)を合わせ64 unique passed / 0 failed。内訳 lib17/auth_values6/binary1/panes6/runtime6/terminal_stream7/tls4/auth_lifecycle17。
- 上記計126 unique。全体試験を理由なく二重実行せず、新変更・不具合に関係するtargetだけを再実行した。
- workspace全target compile、terminal/server clippy -D warnings、fmt（vendor再帰なし）成功。Python current client compile成功。
- release HTTP/WS+HTTPS/WSSの実process smoke成功。初回close不具合はD6で修正・再検証。
- committed afe9fb2ab328ca5a6de3a394c00cd5dcc13eb351の外部worktreeで15入口smoke成功。config exact bytes/SHA復元確認（external-smoke-env.json）。

## 受け入れ基準ごとの判定
- AC1: pass — release WSSで実workspace/PTYの購読snapshot/差分/resize/output/stop、Rust実WSで連続更新/終了/domain変更を確認。state_read consumerもcurrent契約へ直接変更。
- AC2: pass — 手製native VT/色/underline/リンク/履歴/alt/cursor/mode/metadata、全byte分割、REP/UTF8/syncの途中snapshot、commit辞書再構成と2observerを確認。唯一のserver parserを維持しclientへhidden parserを複製しない。
- AC3: pass — 実WS再接続で同じrunのCOMPLETE状態、通常server restartで同UUID/not_running/明示start新run、旧connection/run拒否。別valid sessionへのCID流用も拒否。
- AC4: pass — row per-pane/global budget/最終Arc所有、観測失敗とPTY/query独立、bounded writer、lazy unsubscribe、8購読上限/解除、future ACK拒否、未ACKの1 transaction→1013と別client/PTY継続、logout/globalstop/accepted IO・子/FD settlementを確認。
- AC5: pass — scoped正負/全consumerstatic/release/committed外部smoke/local task commits済み。taskcheck/cross済み、fresh finalは次review工程で実施し親台帳はそこで同期する。画像/OS/正式性能は本leaf対象外。

## 失敗の証跡
このtest工程では失敗が発生していない。codingで確認した初回試験の誤前提はD3、close不具合はD6に記録。以下は修正箇所だけを戻して再buildし失敗を確認したraw（意図した負対照）。各original sourceはexact bytes/SHAで復元し、再buildしたpositiveもresearch/に保存。最終現在sourceとSHAの一致を確認した。

### negative-idle-sync.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.73s
     Running tests/terminal_stream.rs (target/debug/build/sodashitsu-server/9e6711bfb7bb1626/out/terminal_stream-9e6711bfb7bb1626)

running 1 test
test continuous_native_snapshots_two_observers_partial_utf8_idle_sync_alt_resize_and_eof ... FAILED

failures:

---- continuous_native_snapshots_two_observers_partial_utf8_idle_sync_alt_resize_and_eof stdout ----

thread 'continuous_native_snapshots_two_observers_partial_utf8_idle_sync_alt_resize_and_eof' (1667558) panicked at crates/server/tests/terminal_stream.rs:202:14:
stream event timeout: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    continuous_native_snapshots_two_observers_partial_utf8_idle_sync_alt_resize_and_eof

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 6.13s

error: test failed, to rerun pass `-p sodashitsu-server --test terminal_stream`
```

### negative-close-flush.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused import: `SinkExt`
 --> crates/server/src/runtime/ws.rs:7:20
  |
7 | use futures_util::{SinkExt, future::select_all};
  |                    ^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.02s
     Running tests/terminal_stream.rs (target/debug/build/sodashitsu-server/9e6711bfb7bb1626/out/terminal_stream-9e6711bfb7bb1626)

running 1 test
test client_close_handshake_is_completed_before_connection_capability_is_released ... FAILED

failures:

---- client_close_handshake_is_completed_before_connection_capability_is_released stdout ----

thread 'client_close_handshake_is_completed_before_connection_capability_is_released' (1679455) panicked at crates/server/tests/terminal_stream.rs:459:5:
server did not complete websocket close handshake: Ok(Some(Err(Protocol(ResetWithoutClosingHandshake))))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    client_close_handshake_is_completed_before_connection_capability_is_released

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sodashitsu-server --test terminal_stream`
```

## 起動確認（smoke）
現在の既存--server入口がcurrent WS/PTYとHTTPS/WSSを直接検証するため新入口は増やさずconsumerを更新した。共有targetを使い、cleanなowned外部worktreeをcommitted HEADへdetach切替して確認。root configはfinallyで完全復元。以下はaidev smokeの生出力。

```text
smoke: 20261115-native-terminal-stream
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
smoke: pass (exit 0, 15 本)
```

## 未検証の穴（skip / 環境不足）
本leafの実施対象に未解決失敗/skipなし。Vue/TUI描画adapter、画像/clipboard/IME/ファイル転送の製品全機能、各OS実機/実LAN/正式製品性能・配布/更新は親後続taskで未受入。native row copied payloadはallocator/RSS/PSS hard capではない。旧Node state/process/初回引継ぎ/旧wire readerは追加していない。稼働server/実state/元repo/frozen sourceを変更していない。
