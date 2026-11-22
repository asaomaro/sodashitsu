# 調査 · Linux Rust版の複数端末アイドル計測

## 調査の問い

実運用の状態を使わずに、表示中の各PTYを固定の寸法にし、RustサーバーとTUIのPSSとCPUを採取できるか確認する。

## 判明した事実

- `fixtures/perf/conditions.json` と `docs/migration/performance.md` は正式な新旧比較の仕様を固定する。1・9・32ペイン、132列・43行、履歴5000、60秒の待機と180サンプルを各3回。負荷・起動・遅延も別のケースである。
- `tools/perf/sample_linux.py::collect` は指定PIDの 各PIDの `stat` と `smaps_rollup` からPSS、RSS、CPUの増分を採る。PID再利用を拒否し、時刻、失敗、各サンプルを出す。
- `crates/server/src/runtime/http.rs` のペイン `resize` は通常認証と管理接続・runのヘッダを照合し、列・行を指定できる。 `crates/terminal/src/lib.rs::LiveConfig` の既定は履歴5000。現行投影にも列・行・履歴上限がある。
- `scripts/smoke_terminal_tab.py` はRustの通常APIで1・9・32の実PTYタブを作り、外側端末に出た全標識とACKを確認する。自前のPython・Node観測補助は測定対象のサーバーとTUIから独立している。
- 固定候補からの一ペインの予備試行で、実PTYのサイズ報告と投影の132×43・履歴5000を確認し、実バイナリと同じ実行ファイルを持つサーバー・TUIのPIDからPSSを2回取得できた。これは採取経路の確認で、正式な結果ではない。

## 実装アンカー

`tools/perf/sample_linux.py` の既存採取、`scripts/smoke_terminal_tab.py::make_tab` と外側の表示を観測する `viewer`。比較の正式な条件は既存ファイルを参照し、別の校正の記録に正式な合否は付けない。
