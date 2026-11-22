# タスク · RustによるPython音声ワーカーの所有

T2とT3のうち外部仕様とプロセス所有に触る差分を個別点検し、全差分は横断点検を掛ける。各タスクの変更をローカルでコミットする。

- [x] T1 · 固定版のPython音声資産を配置する。
      対象: `crates/server/assets/voice-core/`
      依存: なし
      AC: AC1
      固定コミットのライセンスと29ファイルをそのまま配置し、全ファイルを比較する。モデルやライブラリは導入済みの外部環境から読む。

- [x] T2 · 固定Pythonとやり取りするLinuxのRustワーカーを実装する。
      対象: `crates/server/src/runtime/voice/`、`runtime/mod.rs`と共有子プロセスの所有
      依存: T1
      AC: AC1, AC2, AC3
      固定版の設定、READY、要求ID、WAV、行の上限と期限、終了を実装する。異常行・取消・期限で接続を破棄して所有した親子を回収する。

- [x] T3 · 通常のCLIに音声合成をつなぐ。
      対象: `crates/server/src/bin/soda.rs`、CLIの音声入口と利用手順
      依存: T2
      AC: AC2, AC3
      明示した設定と話者・本文を1件読み、WAVをファイルまたは標準出力へ渡す。割込み時は子の回収を完了させ、終了コードと診断を返す。

- [x] T4 · 実COREと実プロセスで受け入れを検証する。
      対象: 音声ランタイムの統合試験、`scripts/smoke`と実行用スクリプト
      依存: T1, T2, T3
      AC: AC1, AC2, AC3
      導入済みVOICEVOX COREと既存のPythonを固定し、同じ親PIDで2件、配布CLIでWAV、異常応答・期限・割込みでの回収を確認する。
