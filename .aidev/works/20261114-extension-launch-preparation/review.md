# レビュー: 拡張の起動準備

## タスク点検ログ
- T1: 独立点検0件。旧実装oracle72ケースと非UTF8テスト2件pass。
- T2: 独立点検0件。Node filesystem/adapterテスト6件pass。
- [should][conv:-] cross: docs/compat.md旧transport節の環境フィルタ/Node探索を未実装とする記載を、新launch API実装済み・controller後続へ整合した。文書修正のみ。

## 全体レビュー
ラウンド1（実装担当とは別context）: should1 / must0 / nit0。
- [should][conv:-] SODA_TEST_NODEのbasenameがnode以外だとlaunch smokeが指定ファイルを使わない。指定したruntimeへのbin/nodeリンクを隔離cwd内に用意してPATHで選ぶ必要がある。（scripts/smoke_launch.py:17、examples/launch_smoke.rs:44–47）

ラウンド2: 前回修正と追加差分を同独立reviewerが再点検。CHECK: ok / FINDINGS: 0。通算must0 / should1 / nit0、未解決0。

## 判定
全5ACと目的/価値を主担当も照合した。旧ソース照合はrootが実施し、4原本hash/HEAD/cleanをsource-verification.txtへ記録。T4を完了。上位controllerと他OS/性能/製品移行は未完了のまま。人間reviewは未実施。
