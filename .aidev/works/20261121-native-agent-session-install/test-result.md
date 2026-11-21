# 検証 · 標準履歴登録

## T1 · 登録要求と結果

相対PJを拒否する前は、次の入力境界の試験が失敗した。

```text
running 1 test
test agent_transfer::tests::install_uses_the_existing_export_manifest_and_receipt ... FAILED

failures:

---- agent_transfer::tests::install_uses_the_existing_export_manifest_and_receipt stdout ----

thread 'agent_transfer::tests::install_uses_the_existing_export_manifest_and_receipt' (1276308) panicked at crates/protocol/src/agent_transfer/tests.rs:339:9:
assertion failed: Install::parse(bad).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    agent_transfer::tests::install_uses_the_existing_export_manifest_and_receipt

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 69 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-protocol --lib`
```

修正後はprotocolライブラリー70件、frames 5件、native JSON 9件が成功。固定TypeScript版の両エンジンの引数列と、現在PJ・案内・会話IDの境界を観測した。

## T2 · 原文の照合とcwd変換

書換え対象外の同名メンバーを一つにまとめてしまうマップ方式を、実レコード状の負例が検出した。

```text
running 1 test
test source::export::tests::rewrite_preserves_repeated_members_in_claude_rows_and_codex_payloads ... FAILED

failures:

---- source::export::tests::rewrite_preserves_repeated_members_in_claude_rows_and_codex_payloads stdout ----

thread 'tokio-rt-worker' (1285017) panicked at crates/agent-usage/src/source/export/tests.rs:689:13:
Claude: {"cwd":"/moved","marker":2,"sessionId":"11111111-1111-4111-8111-111111111111"}

note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'source::export::tests::rewrite_preserves_repeated_members_in_claude_rows_and_codex_payloads' (1285016) panicked at crates/agent-usage/src/source/tests.rs:42:42:
Error { kind: WorkerPanic, stage: Operation, os_code: None, effect: None, cleanup_incomplete: false }


failures:
    source::export::tests::rewrite_preserves_repeated_members_in_claude_rows_and_codex_payloads

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 45 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-agent-usage --lib`
```

修正後のagent-usageは47件成功。固定版の両エンジン、窓をまたぐUTF-8、原文SHA-256、重複メンバー、変更対象外の値、64MiBの受理と1バイト超の拒否を確認した。入力ファイルの原文は各実行前後で一致した。

## T3 · エンジン別の保存先と履歴不在の証明

再確認と明示設定の検査を足す前の負例が失敗した。

```text
running 7 tests
test source::native_history::tests::an_invalid_explicit_root_disables_install_without_changing_the_read_candidates ... FAILED
test source::native_history::tests::project_names_follow_fixed_utf16_and_literal_override_rules ... ok
test source::native_history::tests::history_rechecks_a_previous_child_that_gains_a_record_during_the_scan ... FAILED
test source::native_history::tests::history_cannot_establish_absence_after_links_budgets_and_list_mutation ... ok
test source::native_history::tests::native_target_rechecks_its_root_even_when_the_same_parent_is_transplanted ... ok
test source::native_history::tests::history_protects_default_and_configured_claude_and_old_and_archived_codex ... ok
test source::native_history::tests::history_places_configured_claude_and_utc_codex_under_verified_ancestors ... ok

failures:

---- source::native_history::tests::an_invalid_explicit_root_disables_install_without_changing_the_read_candidates stdout ----

thread 'source::native_history::tests::an_invalid_explicit_root_disables_install_without_changing_the_read_candidates' (1295347) panicked at crates/agent-usage/src/source/native_history/tests.rs:264:9:
assertion failed: sources.native_history_at(&manifest(engine), "/target",
        fixed_date()).is_none()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- source::native_history::tests::history_rechecks_a_previous_child_that_gains_a_record_during_the_scan stdout ----

thread 'tokio-rt-worker' (1295356) panicked at crates/agent-usage/src/source/native_history/tests.rs:246:9:
assertion `left == right` failed
  left: Absent
 right: Unavailable

thread 'source::native_history::tests::history_rechecks_a_previous_child_that_gains_a_record_during_the_scan' (1295351) panicked at crates/agent-usage/src/source/tests.rs:42:42:
Error { kind: WorkerPanic, stage: Operation, os_code: None, effect: None, cleanup_incomplete: false }


failures:
    source::native_history::tests::an_invalid_explicit_root_disables_install_without_changing_the_read_candidates
    source::native_history::tests::history_rechecks_a_previous_child_that_gains_a_record_during_the_scan

test result: FAILED. 5 passed; 2 failed; 0 ignored; 0 measured; 47 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-agent-usage --lib`
```

修正後のagent-usageは55件成功。既定/設定Claudeと過去/保管Codex、UTC名、UnicodeのPJ名と200/201バイトの境界、不正な明示先、リンク、経路予算、観測済みの子や未存在ルートへの途中追加、物理ルート交換を確認した。

## T4 非上書き配置

`cargo test --offline --locked -p sodashitsu-server --lib runtime::work_transfer::native::tests` の6件が成功。受領原文を維持した両エンジンの登録、別PJの先行履歴の再確認、最終名の先行内容の保持、履歴祖先・ステージ・原文の受付後の交換、履歴探索とアーカイブのリンクの異なる扱いを検証した。配置後の同期失敗では実ファイルが残り、ステージ内の他者のファイルによって掃除だけ失敗したときは、そのファイルを残して同期へ進んだ。

## T5 WebSocketと物理書込み

陰性対照では配置後のPJ変更に `agent_changed` が返り、設定変更前に取得した一覧では後から登録したCodexが表示されなかった。`/tmp/soda-native-install-t5-stale-reply-negative.log` と `/tmp/soda-native-install-t5-repaired.log` に原出力を記録した。修正後の `cargo test --offline --locked -p sodashitsu-server --lib native_install` は5件成功。Claude/Codexの登録直後の一覧と案内付きargv、登録時のrun不変、空白を含むPJで別途実PTYが起動すること、接続を失効させた後も物理回収まで保持する容量、異なるPJの同一IDの競合、親同期失敗、公開後の応答前のPJ変更、旧一覧を再採用しないことを確認した。

## 受け入れ基準ごとの判定

- AC1 — 両エンジンの固定版の記録を基に、受領原文を保ったまま期待する履歴パスへ登録できた。作業先の欄と原文の他の項目、通常WSとBの一覧、履歴IDを比較した。
- AC2 — 案内付きの配列は空白を含むPJ・ID・案内を別々の引数として保持した。履歴登録でrunの件数は変わらず、別の再開操作から選ばれたエンジンの実PTYへ現在PJと固定引数が届いた。
- AC3 — 重複・リンク・途中で不在の確証を失うケース、異なるPJの競合と公開名の衝突、アーカイブの不一致と交換、同期エラーを実ファイルとWSで検証した。確認済みの受領内容、先行履歴、配置済み履歴をそれぞれ観測した。
- AC4 — 配布版と隔離OpenSSHでAの履歴を保ちBだけに登録した。受付前の物理接続の失効とPJ変更では受領アーカイブを保って新規履歴0件。公開後に応答を失った場合は、再選択したBで同じ会話IDとPJを含む1件を確認した。

## 失敗の証跡

coding中の陰性対照はT1〜T5に記録した。配布候補 `aaa62993` の別作業ツリーからの `aidev smoke` では、既に調べたディレクトリーに同じIDが生じたとき、ファイルシステムの更新時刻が同じままで不在扱いになった。

```text
---- source::native_history::tests::history_rechecks_a_previous_child_that_gains_a_record_during_the_scan stdout ----

thread 'tokio-rt-worker' (1381987) panicked at crates/agent-usage/src/source/native_history/tests.rs:246:9:
assertion `left == right` failed
  left: Absent
 right: Unavailable
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'source::native_history::tests::history_rechecks_a_previous_child_that_gains_a_record_during_the_scan' (1381967) panicked at crates/agent-usage/src/source/tests.rs:42:42:
Error { kind: WorkerPanic, stage: Operation, os_code: None, effect: None, cleanup_incomplete: false }


failures:
    source::native_history::tests::history_rechecks_a_previous_child_that_gains_a_record_during_the_scan

test result: FAILED. 54 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s

error: test failed, to rerun pass `-p sodashitsu-agent-usage --lib`
smoke: fail (exit 101, 6 本)
```

## 未検証の穴

releaseのサーバーテストの対象外は、別の実SSHスモークが起動する計測サーバー3件と、別の実行環境を指定するNode・Rust SDK・CLIの8件。本作業の対象に含まれる登録と受領の計測サーバーを実OpenSSHのスモークで個別に起動した。対象は隔離したGNU Linux。別OSの確認は上位作業の検証に残る。

## 実行したもの

- `aaa62993` の別作業ツリー。`cargo test --release --offline --locked -p sodashitsu-server --lib --test runtime -- --test-threads=4` はサーバー985件成功、11件対象外、runtime結合7件成功。受領の実OpenSSHも成功。関連ライブラリーの履歴再確認試験の退行で、この候補の全体スモークは差し戻した。
- `ba82538d` の同じ別作業ツリー。同じ時刻内の追加と、同じstat・件数での名前交換、ファイルから同名のディレクトリー・リンクへの交換を検証した。releaseはagent-usage 57件、persist 72件とcompile-fail 2件、protocol 84件、登録WS 5件、転送23件が成功した。整形検査と実OpenSSHを含む起動確認6本が成功した。

## 起動確認（smoke）

`ba82538d` の標準履歴登録の出力と最終判定。

```text
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-session-install
ok isolated OpenSSH: Claude and Codex installed only on B; A and B receipt bytes unchanged
ok isolated OpenSSH: disconnect-before; selected B settles with 0 history and intact receipt
ok isolated OpenSSH: change-project; selected B settles with 0 history and intact receipt
ok isolated OpenSSH: disconnect-after; selected B settles with 1 history and intact receipt
smoke: pass (exit 0, 6 本)
```

最終の生出力は `/tmp/soda-native-install-t7-exact-smoke.log`。このラウンドでは失敗が発生していない。

## T8 Codexの先頭行の読取り

修正前の変換では読取り上限を越えた行が成功していた。

```text
---- source::export::tests::rewritten_codex_header_must_fit_the_existing_history_reader_window stdout ----

thread 'tokio-rt-worker' (1420973) panicked at crates/agent-usage/src/source/export/tests.rs:693:14:
a rewritten header past 64 KiB cannot be registered: ()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'source::export::tests::rewritten_codex_header_must_fit_the_existing_history_reader_window' (1420972) panicked at crates/agent-usage/src/source/tests.rs:42:42:
Error { kind: WorkerPanic, stage: Operation, os_code: None, effect: None, cleanup_incomplete: false }


failures:
    source::export::tests::rewritten_codex_header_must_fit_the_existing_history_reader_window

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 57 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-agent-usage --lib`
```

修正後はagent-usage 58件と、受領の原文・公開なし・`unavailable`を個別に確認する実WS 1件が成功した。

## T9・T10 設定PJのパスと履歴ディレクトリーの権限

設定したパスを追跡する旧経路と、書込み権限エラーをそのままにしたコードで `cargo test --offline --locked -p sodashitsu-server --lib native_` を実行した。実テストのUIDは1000。

```text
---- runtime::work_transfer::native::tests::native_history_unwritable_leaf_retains_the_verified_receipt stdout ----

thread 'runtime::work_transfer::native::tests::native_history_unwritable_leaf_retains_the_verified_receipt' (1432428) panicked at crates/server/src/runtime/work_transfer/native/tests.rs:207:6:
called `Result::unwrap()` on an `Err` value: Error { kind: Io(PermissionDenied), stage: Prepare, os_code: Some(13), effect: None, cleanup_incomplete: false }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::panes::hub::topology::tests::reports::import_ws::native_install::installation_rejects_links_in_the_configured_project_path stdout ----

thread 'runtime::panes::hub::topology::tests::reports::import_ws::native_install::installation_rejects_links_in_the_configured_project_path' (1432374) panicked at crates/server/src/runtime/panes/tests/agent_import_ws.rs:81:5:
assertion `left == right` failed: {"id":6,"result":{"directory":".soda/agent-memory/8ecba1bf-900e-4d92-a5a4-992f1ba985a6/handoff-dcf98cdc-9de4-43d2-bbfb-6dac654f2ea5","native_path":"/tmp/soda-agent-http-29490e06-303e-487d-8732-8448d8af890f/engine home/.claude/projects/-tmp-soda-agent-http-29490e06-303e-487d-8732-8448d8af890f-project-port/11111111-1111-4111-8111-111111111111.jsonl","resume_argv":["claude","--resume","11111111-1111-4111-8111-111111111111","作業先は/tmp/soda-agent-http-29490e06-303e-487d-8732-8448d8af890f/project-portです。/tmp/soda-agent-http-29490e06-303e-487d-8732-8448d8af890f/project-port/.soda/agent-memory/8ecba1bf-900e-4d92-a5a4-992f1ba985a6/handoff-dcf98cdc-9de4-43d2-bbfb-6dac654f2ea5/SODASHITSU-HANDOFF.mdと同じフォルダーのメモを読み、現在の環境で作業を再開してください。"],"status":"installed"}}
  left: Null
 right: Object {"code": String("agent_not_found")}


failures:
    runtime::panes::hub::topology::tests::reports::import_ws::native_install::installation_rejects_links_in_the_configured_project_path
    runtime::work_transfer::native::tests::native_history_unwritable_leaf_retains_the_verified_receipt

test result: FAILED. 27 passed; 2 failed; 0 ignored; 0 measured; 970 filtered out; finished in 4.23s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後は同じコマンドで29件成功。設定PJの末尾と途中のリンク、受付後に同じ実PJへ向くリンクへの交換、読取り可能だが書込み不可の実ディレクトリーを検証した。受領原文と新規履歴0件を確認した。

## 最終レビュー差し戻し後の起動確認

`2a41ff20` を別作業ツリーで検証。agent-usage 58件、persist 72件とcompile-fail 2件、protocol 84件、登録WS 7件、転送24件、workspace-files 80件、作業先固定17件、合計344件が成功。実OpenSSHと整形を含む起動確認8本が成功した。

```text
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-session-install
ok isolated OpenSSH: Claude and Codex installed only on B; A and B receipt bytes unchanged
ok isolated OpenSSH: disconnect-before; selected B settles with 0 history and intact receipt
ok isolated OpenSSH: change-project; selected B settles with 0 history and intact receipt
ok isolated OpenSSH: disconnect-after; selected B settles with 1 history and intact receipt
smoke: pass (exit 0, 8 本)
```

このラウンドの生出力は `/tmp/soda-native-install-r1-exact-smoke.log`。失敗は発生していない。

## T11 設定PJ内の親要素

固定した通常ディレクトリーを通る `checkout/../project` は、修正前の `cargo test --offline --locked -p sodashitsu-server --lib installation_preserves_configured_parent_components` で拒否された。

```text
---- runtime::panes::hub::topology::tests::reports::import_ws::native_install::installation_preserves_configured_parent_components_without_skipping_links stdout ----

thread 'runtime::panes::hub::topology::tests::reports::import_ws::native_install::installation_preserves_configured_parent_components_without_skipping_links' (1465455) panicked at crates/server/src/runtime/panes/tests/agent_import_ws/native_install.rs:265:13:
assertion `left == right` failed: {"error":{"code":"agent_changed"},"id":5}
  left: Null
 right: "installed"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::import_ws::native_install::installation_preserves_configured_parent_components_without_skipping_links

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 999 filtered out; finished in 0.06s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後の登録WSは8件成功。通常の `checkout/../project` は設定済みの同じPJとして履歴に登録でき、`alias/../project` 中のリンクは拒否された。両方の受領原文を確認した。

## 設定パスの再修正後の起動確認

`e07c94bb` の別作業ツリーで登録WSを含め前回から1件増えた345件が成功した。実OpenSSHと整形を含む起動確認8本すべて成功した。

```text
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-session-install
ok isolated OpenSSH: Claude and Codex installed only on B; A and B receipt bytes unchanged
ok isolated OpenSSH: disconnect-before; selected B settles with 0 history and intact receipt
ok isolated OpenSSH: change-project; selected B settles with 0 history and intact receipt
ok isolated OpenSSH: disconnect-after; selected B settles with 1 history and intact receipt
smoke: pass (exit 0, 8 本)
```

このラウンドの生出力は `/tmp/soda-native-install-r2-exact-smoke.log`。失敗は発生していない。
