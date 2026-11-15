# 検証記録: native TLS

## T1
T1時点のdefault server24試験（lib7/auth_values6/binary1/runtime6/TLS4）とdoc0成功。feature必須auth_lifecycle17件はT3で明示実行して成功。current state/accepted save/lease回帰も実行。HTTPS/WSS/Secure/auth/logout失効、CA/hostname/Host-Origin/plaintext負、material/mismatch/key permission/symlink/容量/複数key/非上書き、8handshake満杯/5s timeout/stop2s以内/再起動成功。raw t1-tests.txt。compiler/clippy成功。

新規host検査で数字dotだけの不正IP文字列をDNS名として通す問題を検知。fix-only revert→cargo test rebuiltでexit101（negative-numeric-host.txt）→exact bytes/hash復元→再build試験exit0（t1-positive-host.txt）。他build/reviewerとは重ねていない。

## T2
両current CLIの入力試験6件（sodactl5/server1）、debug実process TLS script成功。明示CAでlogin/session/state/logout/WSS失効、CA未指定/別CA/hostname不一致を拒否、malformed/超過/symlink CA拒否、HTTPへのCA不適用、不正keyでcurrent状態非上書き、通常restart、停滞TLSを含むSIGTERMを確認。proxyは所有した非listen socketを明示しNO_PROXYは空。clippy両crate全target成功。T2 rawを参照。

## T3のsmoke配置
既存--server入口内でplainとTLSの両release scriptを実行するためconfigは15入口のまま。新表面を未起動にせず、独立CA/portのみで確認する。bindは0.0.0.0、通信試験は所有loopbackへ接続。実LAN環境は親OS/実機段階で別途検証する。

## T3
release --serverがplain/TLS両方成功。全consumer all-features/all-targets check/clippy/fmt成功。CLI全12件成功、default443/IPv6/明示Host正負のunit1件追加成功。server union42（lib7+default443unit1/auth_lifecycle17/auth_values6/binary1/runtime6/TLS4）、CLI12の計54 unique試験（既存source変更のない全体の二重実行なし）、実process debug/release成功。raw t3-*参照。

## 計数の訂正
T1の初稿はdefault実行でfeature必須auth_lifecycleも走ると誤って数えた。rawでは0件だったため、T3で--features test-support --test auth_lifecycleを実行して17件成功を確認した。rawは改変せず保存。最終unique数はserver42/CLI12=54。

## 受け入れ基準ごとの判定
- AC1: pass — release plain/HTTPS/WSS/readyと通常restart、非TLS LAN拒否。
- AC2: pass — Host/Origin/Secure、異常PEM/key/permission/link/容量/current保存の非上書き。
- AC3: pass — 明示CA認証、wrong CA/hostname/未指定CA拒否、WS失効。
- AC4: pass — 8handshake/5s/full拒否、stop2s以内・全permit返却/current accepted保存所有回帰。
- AC5: pass — 全consumer/static/taskcheck/cross/committed外部15smoke、最終reviewへ。

## 起動確認（smoke）
```text
smoke: 20261115-native-server-tls
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --terminal
native terminal smoke: Unicode, buffers/history, checkpoint/reset, owner/replica, complete strings, typed hints, real metrics/status and erase; finite session only
$ cd /tmp/soda-native-tls-external-6piq0l1d/worktree && ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite
smoke: pass (exit 0, 15 本)
```
外部committed d1758d9、config exact復元はexternal-smoke-env.json。

## 失敗の証跡
fix-only revertの再build失敗raw（先に直した新規host判定の負対照）:
```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.47s
     Running tests/tls.rs (target/debug/build/sodashitsu-server/9201a6357814af7f/out/tls-9201a6357814af7f)

running 1 test
test invalid_material_and_public_names_do_not_create_or_repair_state ... FAILED

failures:

---- invalid_material_and_public_names_do_not_create_or_repair_state stdout ----

thread 'invalid_material_and_public_names_do_not_create_or_repair_state' (1179702) panicked at crates/server/tests/tls.rs:322:41:
called `Result::unwrap_err()` on an `Ok` value: ServerHandle { address: 0.0.0.0:44319, status: Running, .. }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    invalid_material_and_public_names_do_not_create_or_repair_state

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --test tls`
```
exact復元・再build正はhost-restoration.json/t1-positive-host.txt。

## 未検証の穴
実LAN環境/他OS/正式性能/PTY/Vueは親後続。本leafは0.0.0.0 bindと所有loopback実transportで検証、旧Nodeや稼働server/実資格情報は使っていない。証明書の自動発行/配布は対象外。
