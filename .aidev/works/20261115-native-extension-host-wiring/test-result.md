# 検証記録

## T1
native107試験成功（lib29、approval Store7、config File4、controller File9/model9/runtime18、launch6、root4、registration10、trust11）。t1-native-tests.txt。後から外部更新を単なる削除でなく同digestのnative Denyへ強化し、runtime18再成功（t1-native-deny-runtime.txt）。設定準備中の変更は実行値を固定してmain_view.titleだけ変更し、全field hashによるlate spawn阻止を検証した。

全consumer/all-target compiler成功。初回はconfig smokeの旧instance_key引数を修正（t1-consumer-initial-check.txt）、libのApprovalLoad lookup取り残しも修正（t1-lib-initial-check.txt）。clippy初回は試験の不要な参照1件、修正後成功。失敗ログを削除しない。

## 負対照
StoreのCorrupt拒否1行だけを空初期化へ戻し、cargo testで再build。invalid_approval_is_never_overwrittenが101で失敗した。並行build/testなし。exact bytesとSHA256を復元してStore7件再成功。t1-negative-env.json/t1-restored-approval-tests.txt。

```text
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.47s
     Running tests/approval_store.rs (target/debug/build/sodashitsu-extension-host/c6568a8c7c5708f6/out/approval_store-c6568a8c7c5708f6)

running 1 test
test invalid_approval_is_never_overwritten ... FAILED

failures:

---- invalid_approval_is_never_overwritten stdout ----

thread 'invalid_approval_is_never_overwritten' (601734) panicked at crates/extension-host/tests/approval_store.rs:96:18:
called `Result::unwrap_err()` on an `Ok` value: WriteReport { changed: true }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    invalid_approval_is_never_overwritten

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-host --test approval_store`
```

## 未検証の穴
未使用旧source/fixture/toolの物理削除は次leaf。製品server/Vue/TUI/desktop/services、他OS、正式Node比較性能は未完了。旧oracle一致を現在の受入に用いない。

production release --config/--controller/--launch（override検証含む）、clippy -D warnings、doc3件、fmt成功。gix lock新規52package/既存version削除0をroot確認。

## T2
production3入口はT1で実行済み、現T2ではsource変更なく二重実行せず。compiler/fmtとroot export/consumer/feature/lock監査成功。smokeCommandsは10から13入口へ追加。cross R1資料不整合1件修正/R2ゼロ。

## 起動確認（smoke）
committed7879371の外部detached worktree、native13入口成功。config完全bytes/SHA復元（external-smoke-env.json）。

```text
smoke: 20261115-native-extension-host-wiring
$ cd /tmp/soda-native-host-external-rc7tujtg/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-host-external-rc7tujtg/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-host-external-rc7tujtg/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-host-external-rc7tujtg/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-host-external-rc7tujtg/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-host-external-rc7tujtg/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-host-external-rc7tujtg/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-host-external-rc7tujtg/worktree && ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-host-external-rc7tujtg/worktree && ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-host-external-rc7tujtg/worktree && ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-host-external-rc7tujtg/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-native-host-external-rc7tujtg/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-host-external-rc7tujtg/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
smoke: pass (exit 0, 13 本)
```

## 受け入れ基準ごとの判定
- AC1: pass — native型への直接接続、strict IO/単一schema、旧export/feature解除、root audit。
- AC2: pass — default RegisteredによるRust/Node実子、全field再check、外部Denyによる実子失効。
- AC3: pass — 既存IO/権限/所有/race試験保持、corrupt非上書き負対照/復元成功。
- AC4: pass — static/production3入口/外部13入口/taskcheck/cross成功。fresh finalへ進む。
