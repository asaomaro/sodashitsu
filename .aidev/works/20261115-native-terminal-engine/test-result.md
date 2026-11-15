# 検証: native terminal engine

## T1
- terminal current native suite 34件成功（lib3/engine6/metadata6/parser4/width3/role5/session7）。旧oracle不使用。
- 全workspace/all-features/all-targets compile成功。初回lib test constructor引数不足を修正して再検証。
- clippy -D warnings、workspace fmt成功。初回collapsible-if修正済み。
- vendor compact Cell storage所有9件成功、no-serde kernel compile成功、隔離manifestのVTE no_std+ansi compile成功。旧EXPLICIT_SPACEが残ったtestのみOVERLINEへ直接更新。unsafe/provenance/COW/Row safe swapを保持。
- current product source旧API監査は削除対象のsymbolなし（test名のjs_trim言及だけは「trimしない」の記述）。未使用包括tools/hashpatch/fixture整理は次leaf。
- taskcheck T1 R1 must1（Above line=1境界）、R2ゼロ。各結果を修正前にCLI記録。
- 正式製品/live/他OS/性能未検証。T2 release/probeとT3外部smoke/fresh finalは後続。

## pixel乗算: fix-only負対照とexact復元

u32積だけを元u16積へ戻し再build→101。別build/testを並行しない。finallyでexact bytes復元+SHA、再build同じ試験0。

```text
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.86s
     Running tests/native_engine.rs (target/debug/build/sodashitsu-terminal/5e99967115491597/out/native_engine-5e99967115491597)

running 1 test
test real_pixel_metrics_use_wide_arithmetic_and_resize_tracks_geometry ... FAILED

failures:

---- real_pixel_metrics_use_wide_arithmetic_and_resize_tracks_geometry stdout ----

thread 'real_pixel_metrics_use_wide_arithmetic_and_resize_tracks_geometry' (809098) panicked at third_party/alacritty_terminal/src/term/mod.rs:2373:25:
attempt to multiply with overflow
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    real_pixel_metrics_use_wide_arithmetic_and_resize_tracks_geometry

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-terminal --test native_engine`
```

復元証跡:

```text
exact bytes restored
SHA256 a2bb30c9bcbe6d92bb19939bbaf65f689d65b9ae6c7e32ef59b5c7a5979fc1fc
```

## CSI 1 J: fix-only負対照とexact復元

修正条件line>0だけをline>1へ戻し再build→101。finally exact bytes復元+SHA、再build同じ試験0。

```text
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.84s
     Running tests/native_engine.rs (target/debug/build/sodashitsu-terminal/5e99967115491597/out/native_engine-5e99967115491597)

running 1 test
test erase_above_includes_first_row_when_cursor_is_on_second_row ... FAILED

failures:

---- erase_above_includes_first_row_when_cursor_is_on_second_row stdout ----

thread 'erase_above_includes_first_row_when_cursor_is_on_second_row' (817335) panicked at crates/terminal/tests/native_engine.rs:17:5:
assertion `left == right` failed
  left: 'A'
 right: ' '
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    erase_above_includes_first_row_when_cursor_is_on_second_row

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-terminal --test native_engine`
```

復元証跡:

```text
exact bytes restored
SHA256 c395787e208d4a862c3927b97211478042ccc87e0f15c0dd4607fdcd57e9d234
```

## T2 production/静的検査
- release terminal_smoke成功。完全string/ST途中checkpoint、typed progress、実pixel/scheme/status、erase境界も実行。
- release engine_memoryのempty/history/richを隔離子processで起動し、各exit0/schema2/native幅/firstLine/history0または5000を確認（t2-native-probes.json）。正式性能測定ではない。
- workspace fmt/diff check成功。cross R1should1（OSC BEL説明）を修正、R2ゼロ。

## T3 起動確認（committed外部worktree）
HEAD7bcc783、/tmp/soda-native-engine-external-ch_e97cp/worktree、shared target。14入口すべてexit0。root configの一時prefixはfinally exact bytes復元、前後SHA256 9dc24940200a8d87e5a0d7846fde151bf333479c227c118676e43cd856b03575。

```text
smoke: 20261115-native-terminal-engine
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-native-engine-external-ch_e97cp/worktree && ./scripts/smoke --terminal
native terminal smoke: Unicode, buffers/history, checkpoint/reset, owner/replica, complete strings, typed hints, real metrics/status and erase; finite session only
smoke: pass (exit 0, 14 本)
```

## AC判定
- AC1 pass: old opt-in/Params/Mirror/alias/JS quirk source経路撤去、全consumer compile。未使用artifactは次leaf、親T3未完了。
- AC2 pass: current native34試験/Cell所有9試験、正負/部分/取消/overflow/checkpoint/role、2つの修正負対照とexact復元。
- AC3 pass: typed current context/metadata、static、release smoke/3probe、committed外部14smoke。fresh final実施中。

## 未検証の穴
live PTY/server/Vue/TUI/desktop/画像/clipboard/IME/永続製品復元、他OS実機、正式性能は親後続。finite engineをそのままliveへ接続しない。旧artifact包括削除は次leaf。本workでconverterや旧readerを作らない。

## fresh final R1差戻し: 通常LNM
LF/VT/FFをnewlineへ接続。mode20有効/無効とESC Dの区別をnative回帰試験に追加。指摘はreview.mdへ記録後、review sent_back→test/coding unapprove→coding start。

fix-only再build負対照101、finally exact bytes/SHA復元、再build正対照0。他build/testと負対照は並行しない。

```text
   Compiling vte v0.15.0 (/workspaces/sodashiitsu-rust/third_party/vte)
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.07s
     Running tests/native_engine.rs (target/debug/build/sodashitsu-terminal/5e99967115491597/out/native_engine-5e99967115491597)

running 1 test
test c0_newlines_follow_lnm_while_index_keeps_the_column ... FAILED

failures:

---- c0_newlines_follow_lnm_while_index_keeps_the_column stdout ----

thread 'c0_newlines_follow_lnm_while_index_keeps_the_column' (835469) panicked at crates/terminal/tests/native_engine.rs:15:9:
assertion `left == right` failed
  left: (2, 1)
 right: (1, 1)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    c0_newlines_follow_lnm_while_index_keeps_the_column

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-terminal --test native_engine`
```

```text
exact bytes restored
SHA256 8cca592875ac04733497042ccde474c7c260304932ba101abdffe0555af49735
```

## LNM修正後の検証
- terminal current35件/失敗0、全consumer compile/clippy/fmt成功。既存Cell所有9件はstorage不変更のため再実行なし。
- 修正commit b200af0を/tmp/soda-native-lnm-external-9jkldny6/worktreeでterminal release再build+起動。root config exact復元/SHA一致。影響ない13入口は7bcc783の14入口成功を採用し、全体を理由なく繰り返さない。

```text
smoke: 20261115-native-terminal-engine
$ cd /tmp/soda-native-lnm-external-9jkldny6/worktree && ./scripts/smoke --terminal
native terminal smoke: Unicode, buffers/history, checkpoint/reset, owner/replica, complete strings, typed hints, real metrics/status and erase; finite session only
smoke: pass (exit 0)
```

fresh final R2修正差分再review待ち。未検証穴と旧artifact次leaf範囲は不変。

最終判定: fresh final R2ゼロ、AC1–3 pass。現leafをlocal着地し、親T3の旧artifact cleanupを継続する。
