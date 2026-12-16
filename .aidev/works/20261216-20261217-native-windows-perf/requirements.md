# Requirements: 20261216-20261217-native-windows-perf (`T11.02.windows`)

## Goal
2026-12-16 利用者決定に基づき、Windows 11 実機上で Rust 版と固定 Node 版（`176b2025`）の **デスクトップアプリ待機**（`native-desktop`）および **TUI クライアント待機**（1・9・32 ペイン）を同条件で正式比較し、**Windows `server-tui` 比較は「比較不成立」**と明記したうえで `T11.02.windows` の受入可否を判定する。

## Scope（2026-12-16 利用者決定準拠）
1. **Windows デスクトップアプリ待機（`native-desktop`, ペイン 0, WebView 閉）**:
   - Rust: Windows ネイティブ `soda-desktop-assistant-win.exe`（現 HEAD ビルド）
   - Node: 固定 `176b2025` Windows 版 `@sodashitsu/desktop-assistant`（Electron 45 Windows、Windows 隔離 Node `v26.13.1` + `pnpm` でビルド）
   - 指標: Windows **Private Bytes**（予算 ≤ 0.50× Node）、**Working Set**（予算 ≤ 0.60× Node）を別指標として記録、**CPU%**（1 論理コア = 100%、予算 ≤ `max(0.80 × Node, 0.5%)`）
   - 条件: 60s warmup、180s @ 1s 間隔、3 ラウンド交互採取（計 6 試行）、全マニフェストが `tools/perf/protocol.py validate` を通過すること。
2. **Windows TUI クライアント待機（1・9・32 ペイン構成）**:
   - Rust: Windows ネイティブ `soda-tui.exe`（現 HEAD ビルド、`--url <url> --pane <pane_id> --cols 132 --rows 43` で WSL2 隔離 `soda serve` へ接続）
   - Node: 固定 `176b2025` Windows 版 `@sodashitsu/tui`（Node `v26.13.1`、WSL2 隔離 Node `176b2025` サーバーへ接続）
   - 同等性注記: `soda-tui.exe` は単一ペイン attach 仕様のため、1 ペイン構成が両者同一の 1 ペイン描画条件となる。9・32 ペイン構成では両側サーバーに 9・32 ペインを展開した状態で Windows クライアントを測定し、Rust 側が単一ペイン attach である描画範囲差を結果に明記する。
   - 指標: Windows 側 TUI クライアントプロセスの **Private Bytes**（予算目標 ≤ 0.70× Node）、**Working Set**（併記）、**CPU%**（予算目標 ≤ `max(0.80 × Node, 0.5%)`）
   - 条件: 1・9・32 ペイン（132×43、scrollback 5000）、60s warmup、180s @ 1s 間隔、3 ラウンド交互採取（計 18 試行）、scheduling tolerance 500ms、PID + CreationTime 照合でプロセス再利用・離脱を検出。
3. **Windows `server-tui` 比較**:
   - Rust `soda serve` は Linux/WSL2 専用であり Windows ネイティブサーバーを持たないため、同条件の Windows `server-tui` 比較は **「比較不成立」** として `docs/migration/performance.md` および `test-result.md` に理由を明記する。
4. **環境・安全境界**:
   - 既存の Windows システム Node（v24.19.0）や実運用状態には一切手を触れず、Node `v26.13.1` + `pnpm`・Node `176b2025` 参照ビルド・Rust Windows target はすべて `%TEMP%` 配下の隔離ディレクトリへ配置する。
   - Windows 電源プランは `timeout -k 3 10 cmd.exe /c "powercfg /getactivescheme" </dev/null` で測定前後に Balanced を確認する。

## Acceptance Criteria
- **AC1 (固定ビルド・来歴)**: Windows 隔離 Node `v26.13.1` + `pnpm`、Node `176b2025` Windows 版（`@sodashitsu/tui`, `@sodashitsu/desktop-assistant` + Electron 45 Windows）、現 HEAD の Windows Rust バイナリ（`soda-desktop-assistant-win.exe`, `soda-tui.exe`）、および Scenario 2 で接続する WSL2 側サーバー成果物（`target/release/soda`, `/tmp/soda-node-reference-full/source`）のバージョン・commit・SHA-256 を記録する。
- **AC2 (Windows 読み取り専用コレクタ & 単体試験)**: Win32 API（`GetProcessMemoryInfo` / `PROCESS_MEMORY_COUNTERS_EX.PrivateUsage` & `WorkingSetSize` + `GetProcessTimes` + `CreateToolhelp32Snapshot` で子プロセスツリーと CreationTime を照合する native Windows Python 3.14 読み取り専用コレクタ `tools/perf/sample_windows.py`）およびハーネス `tools/perf/windows_paired_perf.py`・単体試験を実装し通過させる。
- **AC3 (正式測定: Desktop Standby 6 試行 + TUI Client 18 試行)**:
  - Desktop Standby: 6/6 有効、`private-bytes` / `working-set` 全 4 マニフェストが `tools/perf/protocol.py validate` 通過。
  - TUI Client: 18/18 有効、scheduling tolerance 500ms 以内、PID/CreationTime 一致、全生データ gzip 保存。
  - 予算超過がある場合は誠実に記録し、未受入（`remaining`）維持または最適化判断を行う。全基準通過時のみ `T11.02.windows` を `accepted` に更新する。
- **AC4 (記録・台帳同期・独立レビュー・厳格検証)**: `docs/migration/performance.md`、`docs/migration/progress.json`/`progress.md`、親 `tasks.md`、本ワーク `test-result.md`/`review.md` を同期し、`migration-progress.py --check --previous`、`aidev smoke`、独立最終レビュー `FINDINGS: 0`、`aidev verify --strict` を通して `main` へマージする。
