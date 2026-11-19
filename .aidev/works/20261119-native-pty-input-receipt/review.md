# 点検 — 追跡付きPTY入力

## タスク点検ログ

T1とcrossの独立点検は指摘0件。既存キューの上限と共通の順番、期限と停止、書込み量を通知する所有者、機能なしの入口、実PTYでの全量・途中・未開始を照合した。

## Round 1

- [should] 実PTY試験は受け付けた追跡結果をすべて受け取っている。結果の受取側を捨てた後に同じwriterが追跡付き入力を一度書き、後ろの通常入力も元の順で書くことを直接検証する。根拠は `crates/pty/src/linux/mod.rs` の `tracked_real_input_reports_all_bytes_and_discards_expired_bytes`。 [conv:-]

### T3後の全体点検

CHECK: ok
FINDINGS: 0

実PTYで受取側破棄、追跡付き入力、通常入力を同じ経路に通し、元のバイト順で一度ずつ届く試験と、受取側の都合でスキップする変更が失敗する負対照を確認した。

## Round 2

CHECK: ok
FINDINGS: 0

最終独立レビューで、受領値をwriterの処理前に捨てる実PTY試験と、負対照の読戻し期限切れを確認した。読戻しは期待する12バイトの範囲で順序を検証する。現行writerがパケットを再投入しないことはコードで確認した。製品 `0ebd1cf`、配布のRust45件と実PTYスモーク、ログSHAを照合した。
