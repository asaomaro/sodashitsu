# 独立点検 · 要約用の会話読み取りと保存

## 要件

R1の4件を受け、固定JSONL、入力と並行枠の境界、除外行の追記から次の本文、再起動後に同じ会話と別会話で観測する値を書いた。R2の残指摘は0件。

## 設計

R1の4件を受け、保存の最終段階で記録の同一性も照合する。未読の末尾と既読範囲の欠落を区別し、本文制限とJSONのエンコード制限をそれぞれ定めた。R2の指摘を受け、許可前の失効では旧レコード、置換後の失効では確定済みの新レコードを維持することを検証項目に分けた。

## 構造設計

R1の3件を受け、記録・権限の判定と原子的な置換、実IOの所有、ACごとの試験を明示した。R2の指摘を受け、保存済み内容の再読経路でも現在記録のCursorを照合することを図に記した。

## タスク

R1の4件を受け、境界のフィクスチャと観測点、実IO保留中の枠、失効前後のディスク、固定リリースのコマンドを追記した。R2の残指摘は0件。

## タスク点検ログ

### T1

- R1 must。通常の会話の16MiBの上限を維持し、要約で必要な長い行は50MiBの実読取り枠内で走査する。20MiB行の直後の本文を取得し、全体枠で行を終了できない場合は `blocked_by_record` と未処理位置を返す。
- R1 should。記録のFDを開いた直後に親を交換する実ファイル試験を追加した。FDの旧内容を読めても、その結果は公開しない。

R2の残指摘は0件。Claude CodeとCodexの物理ログ、50ページ・50MiB・100,000 UTF-16単位、末尾・欠落・上限超過・ファイル交換を含む `sodashitsu-agent-usage` の79件が成功した。復元後ログは `/tmp/soda-native-summary-cache-t1-restored.log`。要約の長い行の走査を16MiBに戻し、公開前の同一パス照合を外した負対照では、対象の三件が失敗した。

```text
---- source::summary::tests::summary_reports_a_single_record_that_cannot_fit_the_whole_budget stdout ----

thread 'source::summary::tests::summary_reports_a_single_record_that_cannot_fit_the_whole_budget' (1228019) panicked at crates/agent-usage/src/source/summary/tests.rs:283:5:
assertion `left == right` failed
  left: 16777216
 right: 52428800

---- source::summary::tests::summary_can_skip_a_long_record_that_exceeds_the_normal_page_scan stdout ----

thread 'source::summary::tests::summary_can_skip_a_long_record_that_exceeds_the_normal_page_scan' (1228015) panicked at crates/agent-usage/src/source/summary/tests.rs:261:5:
assertion `left == right` failed
  left: 0
 right: 20971579


failures:
    source::summary::tests::summary_can_skip_a_long_record_that_exceeds_the_normal_page_scan
    source::summary::tests::summary_rejects_an_open_descriptor_after_its_directory_is_replaced
    source::summary::tests::summary_reports_a_single_record_that_cannot_fit_the_whole_budget

test result: FAILED. 5 passed; 3 failed; 0 ignored; 0 measured; 71 filtered out; finished in 0.32s

error: test failed, to rerun pass `-p sodashitsu-agent-usage --lib`
```

### T2

- R1 should。Linuxの別テストプロセスで、既存レコードの保存後に `RLIMIT_FSIZE` を下げ、保存候補の実際の書込みを失敗させた。旧判定コールバックだけを失敗させるケースと区別した。
- R2 should。I/Oプールがパニックを吸収するため、最終判定の呼出し数を明示的に記録した。小さい正常保存が1回呼び、FSによる保存候補の失敗時も回数と旧データのバイト列が変わらない。

R2の修正を絞った独立確認の残指摘は0件。閉じた型、別source、UTF-8とJSONの独立した上限、置換前の旧データ維持、置換後の不確かな結果を含めた5件が成功した。原ログは `/tmp/soda-native-summary-cache-t2-kernel.log`。カーネル上限を最初から設定した試行では試験の準備も失敗したため、上限を正常保存後だけに掛けるようにした（原ログ `/tmp/soda-native-summary-cache-t2-physical.log`）。

### T3

- R1 must。呼出し元が消えた更新は除外行だけでも保存しない。接続を残したまま実ファイルを開いた後で呼出しを取り消し、既読位置と本文を維持することを確認した。
- R1 must。置換後も同じパスの実会話記録の同一性とCursorを照合してから結果を渡す。同じ権限・run・会話IDのまま同名ファイルが交換された場合は、保存済みの本文をディスクに残し、古い会話向けの応答を競合にする。
- R2 must。取消判定を最終許可ゲートの内側で実行する。完成したモデル本文を保存許可内で止め、完了の呼出しを閉じてから進めても旧ファイルが残る。
- R2 should。置換後に共有読み取り枠で照合できなければ `outcome_unknown` とする。通常のWebSocket二接続の実ログFDで枠を占有し、両方の読取りを終えた後に保存済み本文が再読できることを確認した。

修正後の13件はすべて成功した。各判定を外した負対照では、取消2件、同名交換1件、共有枠不足1件が失敗した（9件成功、4件失敗）。元実装をバイト比較で復元して試験を再実行する。原ログは `/tmp/soda-native-summary-cache-t3-r3.log`、`/tmp/soda-native-summary-cache-t3-negative.log`、`/tmp/soda-native-summary-cache-t3-restored-t4.log`。タスク点検二巡の追加修正は横断点検と最終レビューで再確認する。

### 横断点検

- R1 should。作業の呼出しが失われた後に共有Readerが独自の期限まで読取りを継続していた。呼出し元と正確な接続・アタッチメント・runの失効を既存Readerの処理コンテキストまで伝え、真のIO終了後に共有読取りと要約の両方の枠を返す（`06c514ec`）。

R2の残指摘は0件。接続が有効なまま、実FDの読取りへ1秒以内に取消が届く。そのFDを試験が保持し、もう一つの作業を有効に保った状態で、同じ会話と第三の会話の受付が拒否される。修正後の14件は成功した（`/tmp/soda-native-summary-cache-cross-r2.log`）。呼出し元の取消をReaderへ伝えない負対照では対象の1件が失敗した（`/tmp/soda-native-summary-cache-cross-negative.log`）。固定リリース候補は復元済みの `06c514ec`。

## 最終独立レビュー R1 · 06c514ec

- [should] AC1。要約の入力が型付きの会話種別・セッションIDを直接持たず、除外行だけの更新や未完末尾で識別子が失われる。両方を入力へ付けて現在の予約と照合する。根拠 `crates/agent-usage/src/source/summary.rs:15` [conv:-]
- [should] AC3。保存先の親を検査した後で最終コールバックが実ログを読み直す。そこで保存先が交換されると移動後の旧親へ書き込める。ログの照合を保存先の再検査より前に置き、権限と取消だけを最終ゲートで判定する。根拠 `crates/server/src/runtime/storage.rs:565`、`crates/persist/src/atomic.rs:555` [conv:-]

両指摘を `3b4c7e76` で修正した。ClaudeとCodexの本文あり・除外行のみ・未完末尾で同じ要約元を保持する。実ログ照合中に状態ディレクトリを交換しても、移動した旧レコードのバイト列を維持し、新ディレクトリにレコードができないことを確認した。Reader 79件と要約15件が成功した。要約元を誤ったIDにした負対照と、状態ディレクトリ再検査をログ照合より先に動かした負対照はそれぞれ失敗した。

`/tmp/soda-native-summary-cache-source-id-negative.log`

```text
---- source::summary::tests::summary_reads_verified_real_claude_and_codex_files_and_carries_the_cursor stdout ----

thread 'tokio-rt-worker' (1397216) panicked at crates/agent-usage/src/source/summary/tests.rs:85:13:
assertion failed: empty.session_id == session
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'source::summary::tests::summary_reads_verified_real_claude_and_codex_files_and_carries_the_cursor' (1397215) panicked at crates/agent-usage/src/source/tests.rs:42:42:
Error { kind: WorkerPanic, stage: Operation, os_code: None, effect: None, cleanup_incomplete: false }


failures:
    source::summary::tests::summary_reads_verified_real_claude_and_codex_files_and_carries_the_cursor

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 78 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-agent-usage --lib`
```

`/tmp/soda-native-summary-cache-state-parent-negative.log`

```text
---- runtime::panes::hub::topology::tests::reports::summary_cache::summary_cache_state_directory_replaced_during_source_check_rejects_commit stdout ----

thread 'runtime::panes::hub::topology::tests::reports::summary_cache::summary_cache_state_directory_replaced_during_source_check_rejects_commit' (1401550) panicked at crates/server/src/runtime/panes/tests/summary_cache.rs:636:5:
assertion failed: matches!(outcome, Err(Error::Persistence))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::summary_cache::summary_cache_state_directory_replaced_during_source_check_rejects_commit

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1137 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```


## 最終独立レビュー R2 · 3b4c7e76

must・should・nit の残指摘は各0件。型付きの要約元、状態ディレクトリの再確認、最終許可の順、実ディレクトリの回帰試験を固定コミットで確認した。R1のshould 2件を解消した。
