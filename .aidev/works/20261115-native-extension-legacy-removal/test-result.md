# 検証記録

## T1
native56試験成功: approval Store7、config File4、controller File9、Outbox9、rate3、環境3、登録10、承認11。native handwritten flow/env inputsで通常挙動を確認、旧oracleを実行しない。t1-native-tests.txt。

全workspace/all-feature/all-target compiler、host clippy -D warnings、fmt、shell syntax、root旧source/fixture/current参照audit成功。製品runtime動作/APIは変更せず、native通常機能を削除しない。修正バグがない削除/試験置換のためfix-only負対照は追加しない。

## 失敗の証跡
このworkの通常検証では失敗が発生していない。

## 未検証の穴
tools/compat本体・旧contracts台帳・端末xterm profile/quirkは親T3で撤去する。旧toolは廃止fixtureを参照するが現在の受入/入口では使わない。製品server/Vue/services/TUI/desktop、他OS、正式性能は親未完了。dead source削除による製品RAM低下は測定/主張しない。

## T2
source動作変更なし、T1のcompiler/clippy/fmtを二重実行せずcurrent資料と残存範囲をroot監査。旧contracts入口と実行手順を廃止。cross R1ゼロ。外部13入口/fresh finalへ進む。

## 起動確認（smoke）
committed4d3fd24の外部detached worktreeでnative13入口成功。config完全bytes/SHA復元、external-smoke-env.json。

```text
smoke: 20261115-native-extension-legacy-removal
$ cd /tmp/soda-native-cleanup-external-bi1t3fgd/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-cleanup-external-bi1t3fgd/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-cleanup-external-bi1t3fgd/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-cleanup-external-bi1t3fgd/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-cleanup-external-bi1t3fgd/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-cleanup-external-bi1t3fgd/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-cleanup-external-bi1t3fgd/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-cleanup-external-bi1t3fgd/worktree && ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-cleanup-external-bi1t3fgd/worktree && ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-cleanup-external-bi1t3fgd/worktree && ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-cleanup-external-bi1t3fgd/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-native-cleanup-external-bi1t3fgd/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-cleanup-external-bi1t3fgd/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
smoke: pass (exit 0, 13 本)
```

## 受け入れ基準ごとの判定
- AC1: pass — dead source6/専用fixture6/generator不存在、current source参照audit、旧contracts入口解除。端末/tools残存をT3に明記。
- AC2: pass — native56試験/static、taskcheck/cross/外部13smoke。fresh finalへ進む。
