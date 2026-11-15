# 検証記録

## T1
- native registration10試験とcompile-fail doc2試験成功。t1-registration-tests.txt/t1-registration-doc-tests.txt。未検証値のDeserializeと借用getterの変更がcompile不可。
- workspace全feature全target compiler/host clippy -D warnings成功（t1-workspace-check.txt/t1-clippy.txt）。
- coding初回library compileでserde derive feature不足、試験compileで余計なjson macro構文があり修正。生出力t1-initial-compile.txt/t1-initial-test-compile.txt。
- default膨張用fixtureが当初output64KiB内で失敗し、fixtureにargsを足してraw input<64KiB、個別Entry全valid、expanded doc>64KiBの前提を明示して成功。生出力t1-default-fixture-tests.txt。production bug修正ではなく新規試験入力の修正。
- 旧config/approval/launchの全consumer切替は別work。新coreは旧型/readerへ委譲せず、bridge/aliasなし。

## T2
全consumer compiler/host clippy -D warnings/fmtとregistration-only production release起動成功（t2-*.txt）。新core旧型/reader/bridge依存なしのroot audit成功。通常Scope enumだけを共有しIO/起動は実行しない。

## 起動確認（smoke）
committed87cee00の外部detached worktreeでnative9入口を実行、config完全bytes/SHA復元。external-smoke-env.json。

```text
smoke: 20261115-native-extension-registration
$ cd /tmp/soda-native-registration-external-_541ky8f/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-registration-external-_541ky8f/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-registration-external-_541ky8f/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-registration-external-_541ky8f/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-registration-external-_541ky8f/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-registration-external-_541ky8f/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-registration-external-_541ky8f/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-registration-external-_541ky8f/worktree && ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-registration-external-_541ky8f/worktree && ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
smoke: pass (exit 0, 9 本)
```

## 受け入れ基準ごとの判定
- AC1: pass — native/Node argv・主画面/追加views・permission/正常defaultの手製試験と新core旧依存audit。
- AC2: pass — native10/immutable compile-fail2、全consumer compiler/clippy/fmtとcanonical膨張の入力/出力前提。
- AC3: pass — registration-only production/外部9入口/cross。fresh final/local着地へ進む。

## 失敗の証跡
coding中の初回derive/macro compile診断と未充足だった膨張fixtureの生出力をt1-initial-compile.txt/t1-initial-test-compile.txt/t1-default-fixture-tests.txtに保存。修正後すべて成功。test工程開始後の失敗なし。

## 未検証の穴
新coreはまだ旧config/approval/store/controllerへ接続していない。次native承認coreと全consumer直接切替で旧reader/UTF16/raw_json/Legacy起動を削除する。実server/Vue/package/services/他OS/正式性能は親未完了。
