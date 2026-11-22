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
