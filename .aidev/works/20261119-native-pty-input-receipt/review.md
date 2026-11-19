# 点検 — 追跡付きPTY入力

## タスク点検ログ

T1とcrossの独立点検は指摘0件。既存キューの上限と共通の順番、期限と停止、書込み量を通知する所有者、機能なしの入口、実PTYでの全量・途中・未開始を照合した。

## Round 1

- [should] 実PTY試験は受け付けた追跡結果をすべて受け取っている。結果の受取側を捨てた後に同じwriterが追跡付き入力を一度書き、後ろの通常入力も元の順で書くことを直接検証する。根拠は `crates/pty/src/linux/mod.rs` の `tracked_real_input_reports_all_bytes_and_discards_expired_bytes`。 [conv:-]
