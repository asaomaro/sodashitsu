# テスト結果: finite query/metadata

## 実行したもの
- cargo fmt -- --check: pass（vendored依存を再整形する--allは使わない）。
- cargo clippy --workspace --all-features --all-targets -- -D warnings: pass。
- cargo test --workspace --all-features: 242 passed / 0 failed / 0 ignored、47 suite（compile-fail doc tests 2件を含む）。workspace-tests.txt。
- cargo check --workspace、cargo build --workspace --release --all-targets: pass。
- cargo check --locked --manifest-path .aidev/works/20261114-terminal-query-metadata/nostd-probe/Cargo.toml: pass（isolated no_std+ansi）。
- root原典全byte再採取一致、元47/92 objectとfixture bytes不変、133case×2widthのprojection/応答/metadata比較、50path一致。
- root source7file/bundle/map/parser4file hash、owned kernel28file/VTE10file hashとupstreamとの差分patch一致。final-source-audit.json/final-vendor-audit.json。
- T2/T3/T4のfix-only負対照とT5テスト不足検出の負対照: 全て狙ったruntime assertionで失敗、exact bytes/hash復旧し最終検証pass。各negative JSON/raw log参照。

## 受け入れ基準ごとの判定
- AC1: pass — 原典HEAD固定/7file/bundle/map/4parser hashと133case全byte再採取、元fixture無改変。
- AC2: pass — 旧92のquery5差を解消、133case×2幅の宣言projection/応答/metadataが一致。known差は空。
- AC3: pass — 一括/文字分割/partial parser、context/notify、通常/代替/history、復元pending重複無し。gold比較後live/split/restoredを直接操作してhidden stateも比較。
- AC4: pass — title/progress/cwd/50path、invalid/sanitize/RISとnew batch reset、Windows初期context/復元/変更通知を型つきAPIから検証。
- AC5: pass — default trace/opt-in、borrow、u32/32+32、raw OSC/DCS/C1/abort、予算/Poisoned/Arc、ライセンス/監査/cfgを確認。
- AC6: 検証範囲pass — taskchecks/cross/全体checks/外部13smoke通過。独立最終review R1指摘0を通過しlocal着地する。親T3は未完了。

## 失敗の証跡
実装修正前と負対照の生出力を保存している。下は各raw logのruntime失敗部をそのまま抜粋し、全文は同名ファイルに保持する。最終workspace runは失敗0。

### negative-c1-csi-abort.txt

```text

thread 'source_query_responses_have_exact_content_order_and_absence' (3077164) panicked at crates/terminal/tests/queries.rs:83:9:
assertion `left == right` failed: query-c1-controls
  left: Array [String("\u{1b}[?1;2c"), String("\u{1b}[1;1R"), String("\u{1b}]10;rgb:f8f8/f8f8/f2f2\u{7}"), String("\u{1b}P1$r0m\u{1b}\\"), String("\u{1b}]10;rgb:f8f8/f8f8/f2f2\u{7}"), String("\u{1b}[1;1R"), String("\u{1b}[2;1R")]
 right: Array [String("\u{1b}[?1;2c"), String("\u{1b}[1;1R"), String("\u{1b}]10;rgb:f8f8/f8f8/f2f2\u{7}"), String("\u{1b}P1$r0m\u{1b}\\"), String("\u{1b}[1;1R"), String("\u{1b}[2;1R")]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-c1-ind-abort.txt

```text

thread 'source_query_responses_have_exact_content_order_and_absence' (3077420) panicked at crates/terminal/tests/queries.rs:83:9:
assertion `left == right` failed: query-c1-controls
  left: Array [String("\u{1b}[?1;2c"), String("\u{1b}[1;1R"), String("\u{1b}]10;rgb:f8f8/f8f8/f2f2\u{7}"), String("\u{1b}P1$r0m\u{1b}\\"), String("\u{1b}[1;1R"), String("\u{1b}P1$r0m\u{1b}\\"), String("\u{1b}[2;1R")]
 right: Array [String("\u{1b}[?1;2c"), String("\u{1b}[1;1R"), String("\u{1b}]10;rgb:f8f8/f8f8/f2f2\u{7}"), String("\u{1b}P1$r0m\u{1b}\\"), String("\u{1b}[1;1R"), String("\u{1b}[2;1R")]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-context-replay.txt

```text

thread 'context_notify_and_partial_osc_checkpoint_restore_without_duplicate_responses' (3077676) panicked at crates/terminal/tests/queries.rs:135:5:
assertion `left == right` failed
  left: ["\u{1b}]10;rgb:f8f8/f8f8/f2f2\u{7}"]
 right: ["\u{1b}]10;rgb:AaAa/BbBb/CcCc\u{7}"]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-convert-eol-lf.txt

```text

thread 'source_options_mouse_sync_and_protection_follow_their_distinct_resets' (2994004) panicked at crates/terminal/tests/kernel_queries.rs:181:5:
assertion `left == right` failed
  left: 2
 right: 1
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-convert-eol-ris.txt

```text

thread 'source_options_mouse_sync_and_protection_follow_their_distinct_resets' (2994453) panicked at crates/terminal/tests/kernel_queries.rs:181:5:
assertion `left == right` failed
  left: 2
 right: 1
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-dcs-utf8.txt

```text

thread 'complete_osc_and_selected_dcs_keep_delimiters_unicode_and_abort' (2939666) panicked at crates/terminal/tests/parser_controls.rs:88:5:
assertion `left == right` failed
  left: [([109], true), ([99, 97, 110, 99, 101, 108], false)]
 right: [([109, 240, 159, 152, 128, 226, 156, 133], true), ([99, 97, 110, 99, 101, 108], false)]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-duplicate2031-before.txt

```text

thread 'full_parameters_and_pending_cursor_reach_the_listener_without_group_loss' (2998057) panicked at crates/terminal/tests/kernel_queries.rs:120:5:
assertion `left == right` failed
  left: [true, true, true]
 right: [true, true]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-duplicate2031.txt

```text

thread 'full_parameters_and_pending_cursor_reach_the_listener_without_group_loss' (2998956) panicked at crates/terminal/tests/kernel_queries.rs:120:5:
assertion `left == right` failed
  left: [true, true, true]
 right: [true, true]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-empty-osc-before.txt

```text

thread 'identifier_only_osc_reaches_the_same_metadata_event_path' (3008118) panicked at crates/terminal/tests/kernel_queries.rs:228:5:
assertion `left == right` failed
  left: [[50, 59, 98, 101, 102, 111, 114, 101], [55, 59, 102, 105, 108, 101, 58, 47, 47, 47, 116, 109, 112, 47, 98, 101, 102, 111, 114, 101]]
 right: [[50, 59, 98, 101, 102, 111, 114, 101], [50], [55, 59, 102, 105, 108, 101, 58, 47, 47, 47, 116, 109, 112, 47, 98, 101, 102, 111, 114, 101], [55]]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-empty-osc.txt

```text

thread 'identifier_only_osc_reaches_the_same_metadata_event_path' (3009049) panicked at crates/terminal/tests/kernel_queries.rs:228:5:
assertion `left == right` failed
  left: [[50, 59, 98, 101, 102, 111, 114, 101], [55, 59, 102, 105, 108, 101, 58, 47, 47, 47, 116, 109, 112, 47, 98, 101, 102, 111, 114, 101]]
 right: [[50, 59, 98, 101, 102, 111, 114, 101], [50], [55, 59, 102, 105, 108, 101, 58, 47, 47, 47, 116, 109, 112, 47, 98, 101, 102, 111, 114, 101], [55]]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-mode66-before.txt

```text

thread 'source_query_responses_have_exact_content_order_and_absence' (3048418) panicked at crates/terminal/tests/queries.rs:83:9:
assertion `left == right` failed: query-modes-set-private
  left: Array [String("\u{1b}[?1;1$y"), String("\u{1b}[?3;0$y"), String("\u{1b}[?6;1$y"), String("\u{1b}[?7;1$y"), String("\u{1b}[?8;3$y"), String("\u{1b}[?9;1$y"), String("\u{1b}[?12;1$y"), String("\u{1b}[?25;1$y"), String("\u{1b}[?45;1$y"), String("\u{1b}[?66;2$y"), String("\u{1b}[?67;4$y"), String("\u{1b}[?1000;2$y"), String("\u{1b}[?1002;2$y"), String("\u{1b}[?1003;2$y"), String("\u{1b}[?1004;1$y"), String("\u{1b}[?1005;4$y"), String("\u{1b}[?1006;2$y"), String("\u{1b}[?1015;4$y"), String("\u{1b}[?1016;1$y"), String("\u{1b}[?1048;1$y"), String("\u{1b}[?47;2$y"), String("\u{1b}[?1047;2$y"), String("\u{1b}[?1049;2$y"), String("\u{1b}[?2004;1$y"), String("\u{1b}[?2026;2$y"), String("\u{1b}[?2031;0$y"), String("\u{1b}[?999;0$y")]
 right: Array [String("\u{1b}[?1;1$y"), String("\u{1b}[?3;0$y"), String("\u{1b}[?6;1$y"), String("\u{1b}[?7;1$y"), String("\u{1b}[?8;3$y"), String("\u{1b}[?9;1$y"), String("\u{1b}[?12;1$y"), String("\u{1b}[?25;1$y"), String("\u{1b}[?45;1$y"), String("\u{1b}[?66;1$y"), String("\u{1b}[?67;4$y"), String("\u{1b}[?1000;2$y"), String("\u{1b}[?1002;2$y"), String("\u{1b}[?1003;2$y"), String("\u{1b}[?1004;1$y"), String("\u{1b}[?1005;4$y"), String("\u{1b}[?1006;2$y"), String("\u{1b}[?1015;4$y"), String("\u{1b}[?1016;1$y"), String("\u{1b}[?1048;1$y"), String("\u{1b}[?47;2$y"), String("\u{1b}[?1047;2$y"), String("\u{1b}[?1049;2$y"), String("\u{1b}[?2004;1$y"), String("\u{1b}[?2026;2$y"), String("\u{1b}[?2031;0$y"), String("\u{1b}[?999;0$y")]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-mode66.txt

```text

thread 'source_query_responses_have_exact_content_order_and_absence' (3076738) panicked at crates/terminal/tests/queries.rs:83:9:
assertion `left == right` failed: query-modes-set-private
  left: Array [String("\u{1b}[?1;1$y"), String("\u{1b}[?3;0$y"), String("\u{1b}[?6;1$y"), String("\u{1b}[?7;1$y"), String("\u{1b}[?8;3$y"), String("\u{1b}[?9;1$y"), String("\u{1b}[?12;1$y"), String("\u{1b}[?25;1$y"), String("\u{1b}[?45;1$y"), String("\u{1b}[?66;2$y"), String("\u{1b}[?67;4$y"), String("\u{1b}[?1000;2$y"), String("\u{1b}[?1002;2$y"), String("\u{1b}[?1003;2$y"), String("\u{1b}[?1004;1$y"), String("\u{1b}[?1005;4$y"), String("\u{1b}[?1006;2$y"), String("\u{1b}[?1015;4$y"), String("\u{1b}[?1016;1$y"), String("\u{1b}[?1048;1$y"), String("\u{1b}[?47;2$y"), String("\u{1b}[?1047;2$y"), String("\u{1b}[?1049;2$y"), String("\u{1b}[?2004;1$y"), String("\u{1b}[?2026;2$y"), String("\u{1b}[?2031;0$y"), String("\u{1b}[?999;0$y")]
 right: Array [String("\u{1b}[?1;1$y"), String("\u{1b}[?3;0$y"), String("\u{1b}[?6;1$y"), String("\u{1b}[?7;1$y"), String("\u{1b}[?8;3$y"), String("\u{1b}[?9;1$y"), String("\u{1b}[?12;1$y"), String("\u{1b}[?25;1$y"), String("\u{1b}[?45;1$y"), String("\u{1b}[?66;1$y"), String("\u{1b}[?67;4$y"), String("\u{1b}[?1000;2$y"), String("\u{1b}[?1002;2$y"), String("\u{1b}[?1003;2$y"), String("\u{1b}[?1004;1$y"), String("\u{1b}[?1005;4$y"), String("\u{1b}[?1006;2$y"), String("\u{1b}[?1015;4$y"), String("\u{1b}[?1016;1$y"), String("\u{1b}[?1048;1$y"), String("\u{1b}[?47;2$y"), String("\u{1b}[?1047;2$y"), String("\u{1b}[?1049;2$y"), String("\u{1b}[?2004;1$y"), String("\u{1b}[?2026;2$y"), String("\u{1b}[?2031;0$y"), String("\u{1b}[?999;0$y")]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-osc-delimiters.txt

```text

thread 'complete_osc_and_selected_dcs_keep_delimiters_unicode_and_abort' (2939175) panicked at crates/terminal/tests/parser_controls.rs:81:5:
assertion `left == right` failed
  left: [([50, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 49, 48, 49, 49, 49, 50, 49, 51, 49, 52, 49, 53, 49, 54, 49, 55, 49, 56, 49, 57, 50, 48, 50, 49, 50, 50, 50, 51], true, true), ([50, 228, 184, 173, 230, 150, 173], false, false)]
 right: [([50, 59, 48, 59, 49, 59, 50, 59, 51, 59, 52, 59, 53, 59, 54, 59, 55, 59, 56, 59, 57, 59, 49, 48, 59, 49, 49, 59, 49, 50, 59, 49, 51, 59, 49, 52, 59, 49, 53, 59, 49, 54, 59, 49, 55, 59, 49, 56, 59, 49, 57, 59, 50, 48, 59, 50, 49, 59, 50, 50, 59, 50, 51], true, true), ([50, 59, 228, 184, 173, 230, 150, 173], false, false)]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-params-u16.txt

```text

thread 'parameters_keep_u32_saturation_and_independent_main_sub_limits' (2938664) panicked at crates/terminal/tests/parser_controls.rs:109:5:
assertion `left == right` failed
  left: ([(65535, []), (65535, []), (25, [1])], [63, 36], 'p')
 right: ([(65536, []), (2147483647, []), (25, [1])], [63, 36], 'p')
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-radix-plus-before.txt

```text

thread 'source_query_responses_have_exact_content_order_and_absence' (3097951) panicked at crates/terminal/tests/queries.rs:83:9:
assertion `left == right` failed: query-color-numeric-indices
  left: Array [String("\u{1b}]4;0;rgb:2121/2222/2c2c\u{7}"), String("\u{1b}]4;1;rgb:ffff/5555/5555\u{7}"), String("\u{1b}]4;10;rgb:6969/ffff/9494\u{7}"), String("\u{1b}]4;2;rgb:5050/fafa/7b7b\u{7}"), String("\u{1b}]4;0;rgb:2121/2222/2c2c\u{7}"), String("\u{1b}]4;1;rgb:ffff/5555/5555\u{7}"), String("\u{1b}]4;1;rgb:ffff/5555/5555\u{7}"), String("\u{1b}]4;1;rgb:ffff/5555/5555\u{7}"), String("\u{1b}]4;10;rgb:6969/ffff/9494\u{7}")]
 right: Array [String("\u{1b}]4;0;rgb:2121/2222/2c2c\u{7}"), String("\u{1b}]4;1;rgb:ffff/5555/5555\u{7}"), String("\u{1b}]4;10;rgb:6969/ffff/9494\u{7}"), String("\u{1b}]4;2;rgb:5050/fafa/7b7b\u{7}"), String("\u{1b}]4;0;rgb:2121/2222/2c2c\u{7}"), String("\u{1b}]4;10;rgb:6969/ffff/9494\u{7}")]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-radix-plus.txt

```text

thread 'source_query_responses_have_exact_content_order_and_absence' (3102772) panicked at crates/terminal/tests/queries.rs:83:9:
assertion `left == right` failed: query-color-numeric-indices
  left: Array [String("\u{1b}]4;0;rgb:2121/2222/2c2c\u{7}"), String("\u{1b}]4;1;rgb:ffff/5555/5555\u{7}"), String("\u{1b}]4;10;rgb:6969/ffff/9494\u{7}"), String("\u{1b}]4;2;rgb:5050/fafa/7b7b\u{7}"), String("\u{1b}]4;0;rgb:2121/2222/2c2c\u{7}"), String("\u{1b}]4;1;rgb:ffff/5555/5555\u{7}"), String("\u{1b}]4;1;rgb:ffff/5555/5555\u{7}"), String("\u{1b}]4;1;rgb:ffff/5555/5555\u{7}"), String("\u{1b}]4;10;rgb:6969/ffff/9494\u{7}")]
 right: Array [String("\u{1b}]4;0;rgb:2121/2222/2c2c\u{7}"), String("\u{1b}]4;1;rgb:ffff/5555/5555\u{7}"), String("\u{1b}]4;10;rgb:6969/ffff/9494\u{7}"), String("\u{1b}]4;2;rgb:5050/fafa/7b7b\u{7}"), String("\u{1b}]4;0;rgb:2121/2222/2c2c\u{7}"), String("\u{1b}]4;10;rgb:6969/ffff/9494\u{7}")]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

### negative-restore-hidden-fixed-test.txt

```text

thread 'fixed_original_matrix_and_split_checkpoint_replay' (3169895) panicked at crates/terminal/tests/compat.rs:191:13:
assertion `left == right` failed: future query checkpoint Mirror6/query-appearance-decstr
  left: (["\u{1b}[?9;2$y", "\u{1b}[?12;2$y", "\u{1b}[20;2$y", "\u{1b}[?66;2$y", "\u{1b}[?1002;2$y", "\u{1b}[?1006;2$y", "\u{1b}[?1016;2$y", "\u{1b}[?2026;2$y", "\u{1b}]10;rgb:f8f8/f8f8/f2f2\u{7}", "\u{1b}[?997;2n", "\u{1b}P1$r0\"q\u{1b}\\", "\u{1b}[?997;1n"], Metadata { title: "", progress: None, cwd: None })
 right: (["\u{1b}[?9;2$y", "\u{1b}[?12;2$y", "\u{1b}[20;2$y", "\u{1b}[?66;2$y", "\u{1b}[?1002;2$y", "\u{1b}[?1006;2$y", "\u{1b}[?1016;2$y", "\u{1b}[?2026;2$y", "\u{1b}]10;rgb:f8f8/f8f8/f2f2\u{7}", "\u{1b}[?997;2n", "\u{1b}P1$r0\"q\u{1b}\\"], Metadata { title: "", progress: None, cwd: None })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
```

## 起動確認（smoke）
committed product HEADの外部detached worktreeで既存13入口を検証する。query/context/metadata/partial checkpointを既存--terminalへ組み込み、新規CLI入口は増えていない。

```text
smoke: 20261114-terminal-query-metadata
$ cd /tmp/soda-query-external-ej1a4zxq/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-query-external-ej1a4zxq/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-query-external-ej1a4zxq/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-query-external-ej1a4zxq/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-query-external-ej1a4zxq/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-query-external-ej1a4zxq/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
$ cd /tmp/soda-query-external-ej1a4zxq/worktree && ./scripts/smoke --requests
request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed
$ cd /tmp/soda-query-external-ej1a4zxq/worktree && ./scripts/smoke --input
input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and stop during rate wait passed
$ cd /tmp/soda-query-external-ej1a4zxq/worktree && ./scripts/smoke --persist
persistence_smoke: read/lock/replace/cancel/pending/cleanup passed
persistence_smoke: release two-process read/modify/write passed
$ cd /tmp/soda-query-external-ej1a4zxq/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-query-external-ej1a4zxq/worktree && ./scripts/smoke --json-boundary
JSON boundary smoke: 2 explicit runtimes, 90 replies/notifications, budget failure, bad-line reset, LF and cleanup passed
$ cd /tmp/soda-query-external-ej1a4zxq/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-query-external-ej1a4zxq/worktree && ./scripts/smoke --terminal
terminal smoke: 2 width profiles, buffers/history, resize, checkpoint/replay, reset, attributes, reverse wrap, compatible queries/metadata/context notifications; finite adoption only
smoke: pass (exit 0, 13 本)
```

環境はexternal-smoke-env.json。committed HEAD62500e7、外部/tmp/soda-query-external-ej1a4zxq/worktree、共有target、root設定のexact bytes復旧を確認。

## 未検証の穴（skip / 環境不足）
- Linux上でWindows path字句規則を比較した。Windows/macOS実機・実PTY/ConPTY・ライブ常駐・Replica role・ANSI snapshot/history wire・画像/clipboard等は本work範囲外で親T3以降へ残す。
- 論理予算はRSS上限ではなく、全体の削減率/性能目標達成は未測定。次はエンジン実メモリの比較を先に実施する。
- 初回workspaceコマンドのcargoがPATH上に無くexit127。絶対path /home/asaomaro/.cargo/bin/cargoで実行し直し全検証成功。製品テストの失敗ではない。
