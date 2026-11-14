# 調査/設計時の証拠

- source-manifest.json: 調査時の clean tracked commit と26ソース hash。distとの一致は未検証。
- probe-frames.mjs / protocol-fixtures.json: 現行TS binary codecを直接実行した8ケース。Rust実装の検証結果ではない。
- probe-reference-server.mjs: 隔離state/port/cwdで1 paneの現行dist serverを起動・終了する予備計測。実利用環境は変更しない。
- baseline-server-{1,2,3}.json: 各回の1秒サンプルとNode CPU。warmup5秒/計測30秒。
- baseline-summary.json / baseline-environment.json: 統計/条件/制約/参照dist hash。性能受入のformal測定ではない。

再採取は移行repoの作業ディレクトリから `node probe-reference-server.mjs <出力JSON絶対パス>` を3つの新規Nodeプロセスで順に実行する。
参照rootとNode依存はprobe記載のものが必要。token/利用者会話/実pane出力は記録しない。
probeが作った一時stateは調査用であり、製品のstateと共有しない。
