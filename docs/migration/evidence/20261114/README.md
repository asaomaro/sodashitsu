# 初回計測の保存記録

2026-11-14 に利用者の稼働環境で取得した初回調査を `/tmp/soda-resource-audit/` から複製した。
各ファイルの SHA-256、元のパス、保存時刻は [manifest.json](manifest.json) に記録する。
これらは過去の観測であり、現在値や移植後の性能を示すものではない。

## 内容

- [summary.json](summary.json): Linux 6プロセスの約120秒/5秒間隔と、Windows の別の30秒サンプル。
- [samples.json](samples.json) / [sample.py](sample.py): Linux の原サンプルと採取コード。CPU は1論理コア100%。RSS/PSSを区別する。
- [windows-processes.json](windows-processes.json): 最初の Windows スナップショット。
- [windows-sample.json](windows-sample.json): その後の30秒計測。Electron WS合計486.5 MiB、音声 Python WS合計274 MiB。Private Bytesは物理常駐量ではない。
- [agents.json](agents.json): 選定した外部エージェント7プロセスの単発スナップショット。上記の基盤6プロセスには含まない。
- [bench-results.json](bench-results.json) / [readonly-bench.mjs](readonly-bench.mjs): 同じプラグイン版の関数を別プロセスで読み取り専用実行した単発ベンチ。結果JSONは実行時出力を保存したもので独立再実行ではない。
- [snapshot.json](snapshot.json) / [extensions.json](extensions.json): 計測付近の workspace/tab/pane/拡張の構成。
- [report.txt](report.txt) / [report.factcheck.md](report.factcheck.md): 当時の下書きと独立点検。下書きの Windows 数値は初回スナップショットで、最終サンプルと時点が異なる。
- [対抗レビュー](../../adversarial-review.md): 方針の独立した反対側レビュー。本文の計測リンクだけ保存先へ更新した。その他の外部パスは当時の参照元を示す。

## 制限

- 完全アイドルの baseline、CPU スタック、ヒープ、長期リーク、OS全体/VRAMの網羅計測ではない。
- 初回計測の終盤と読み取り専用ベンチが同一ホストで重なった。比較用の正式な条件は research で再定義する。
- 全499件のメタデータベンチは画面の25件ページングを再現していない。実稼働が毎周期に全499件を読む根拠には使わない。
- 採取コードとレポートの絶対パスは当時の参照元であり、新リポジトリからの即時再実行を保証しない。再計測の手順は別途整備する。
- snapshot/拡張一覧にはローカルのパスや設定メタデータがある。公開用の匿名化済みデータではない。公開範囲を決める前に確認する。
