# Tasks: 20261216-20261217-native-windows-perf (`T11.02.windows`)

- [x] **T1: Windows 隔離ビルド環境整備（Node 26.13.1 + pnpm、Node `176b2025` Windows 参照版、Rust Windows 最新バイナリ、WSL2 サーバー来歴）** (AC1)
  - 対象: `%TEMP%\soda-win-node-26.13.1`, `%TEMP%\soda-win-node-ref`, `%TEMP%\soda-win-target\release\{soda-desktop-assistant-win.exe,soda-tui.exe}`, `target/release/soda`, `/tmp/soda-node-reference-full/source`
  - 検証: Windows Node `v26.13.1`・`pnpm 10.34.10` 動作確認、Node `176b2025` Windows 版ビルド（Electron 45 Windows `electron.exe` 含む）、Rust Windows バイナリ現 HEAD ビルド（`soda-desktop-assistant-win.exe` SHA `dce68e8d...`, `soda-tui.exe` SHA `b96c7a0c...`）および WSL2 `target/release/soda` SHA `0bbef2ff...` 確認

- [x] **T2: Windows 読み取り専用コレクタ・ペア測定ハーネス・単体試験** (AC2)
  - 対象: `tools/perf/sample_windows.py`, `tools/perf/windows_paired_perf.py`, `tools/perf/test_windows_paired_perf.py`
  - 検証: `test_windows_paired_perf.py` 3/3 PASS + `test_protocol.py` 18/18 PASS（full-shape `native-desktop` fixture の `protocol.py validate` 通過含む）、`--quick` で `desktop-standby`（2/2 PASS, Private Bytes 0.0088× / Working Set 0.025×）および `tui-client` 1p（2/2 PASS, Private Bytes 0.012× / Working Set 0.065×）確認
  - コミット & push

- [x] **T3: Windows 正式測定（Desktop Standby 6 試行 + TUI Client 18 試行）** (AC3)
  - 対象: `evidence/formal-windows-desktop-standby.json.gz`, `evidence/formal-windows-tui-client.json.gz`
  - 検証: 電源プラン Balanced 前後確認、全 24 試行 failure=0・scheduleErrors=0、Desktop Standby 全 4 マニフェスト `protocol.py validate` 通過（Private Bytes 1.40 vs 144.75 MiB = 0.0097×, Working Set 9.92 vs 380.10 MiB = 0.0261×, CPU 0.000% vs 0.107%）、TUI Client 18/18 通過（1p 1.37 vs 84.93 MiB = 0.0161× / 9p 1.35 vs 87.95 MiB = 0.0154× / 32p 1.50 vs 94.98 MiB = 0.0158×, CPU 0.000〜0.006%）

- [x] **T4: 記録・台帳同期・`aidev smoke`・独立最終レビュー・`main` マージ** (AC4)
  - 対象: `docs/migration/performance.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, 親 `tasks.md`, 本ワーク `test-result.md`, `review.md`
  - 検証: Windows `server-tui` 比較不成立の明記、`T11.02.windows` を `accepted`、`migration-progress.py --check --previous`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、独立最終レビュー `FINDINGS: 0`、`./scripts/aidev verify --strict`
  - コミット・push・`main` マージ・push
