# Design: 20261216-20261217-native-windows-perf (`T11.02.windows`)

## 1. Windows 隔離ビルド環境 (AC1)
- **Node `v26.13.1` + `pnpm`（Windows 隔離）**:
  - `https://nodejs.org/dist/v26.13.1/node-v26.13.1-win-x64.zip` を `%TEMP%\soda-win-node-26.13.1\` へ展開（システム `C:\Program Files\nodejs` は不変更）。
  - 同ディレクトリ内の `corepack` または隔離 `npm --prefix` で `pnpm` を導入する。
- **Node `176b2025` Windows 参照版**:
  - 既存の `/tmp/soda-node-reference-full/reference-source.tar`（`176b2025`）を `%TEMP%\soda-win-node-ref\source` へ展開し、Windows 隔離 Node `v26.13.1` + `pnpm` で依存導入・ビルドする（`@sodashitsu/protocol`, `@sodashitsu/client-core`, `@sodashitsu/tui`, `@sodashitsu/desktop-assistant` + Electron 45 Windows バイナリ）。
- **Rust Windows バイナリ（現 HEAD 固定）**:
  - `%USERPROFILE%\.cargo\bin\cargo.exe build --release --locked --target-dir %TEMP%\soda-win-target -p sodashitsu-desktop-assistant --bin soda-desktop-assistant-win -p sodashitsu-tui --bin soda-tui`
  - 成果物 `soda-desktop-assistant-win.exe` および `soda-tui.exe` の SHA-256 を記録する。

## 2. Windows 読み取り専用コレクタ (`tools/perf/sample_windows.py`) (AC2)
- Windows ネイティブ Python (`C:\Python314\python.exe`) の `ctypes` で Win32 API を直接呼び出す読み取り専用コレクタ（対象プロセスの起動・終了・環境読取りを行わない）:
  - プロセスツリー列挙: `kernel32.CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS)` で root PID 配下の全子孫 PID（Electron の GPU/Renderer/Utility 子プロセスを含む）を収集する。
  - プロセス同一性照合: `kernel32.GetProcessTimes` の `CreationTime`（64-bit FILETIME）を PID と組にして記録し、PID 再利用を拒否する。
  - メモリ採取: `psapi.GetProcessMemoryInfo` (`PROCESS_MEMORY_COUNTERS_EX`) より:
    - `PrivateUsage`（= Windows **Private Bytes**、bytes）
    - `WorkingSetSize`（= Windows **Working Set**、bytes）
  - CPU 採取: `kernel32.GetProcessTimes` の `KernelTime + UserTime`（100ns 単位）の区間差分から `100.0 * delta_cpu_s / delta_wall_s`（1 論理コア = 100%）を算出する。
  - 絶対時刻デッドライン: `time.monotonic_ns()` による 1000ms 絶対スロット合わせ（Linux `sample_linux.py` と同一のスケジュール制御・tolerance 500ms）。Windows の `time.sleep` がサブミリ秒早く起床しても `180000 <= last <= 180500` を満たすよう、各サンプル採取前に `time.monotonic_ns() >= target_ns` を保証する。
  - プロセスハンドル権限は `PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ`（失敗時 `PROCESS_QUERY_INFORMATION | PROCESS_VM_READ`）を用い、測定開始前後のプロセスツリー（PID + CreationTime）の安定性を記録・検証する。
  - 出力: 各サンプルに `elapsedMs`, `privateBytes`, `workingSetBytes`, `cpuPercent`, `pidCount` を記録する JSON fragment。

## 3. ペア測定ハーネス (`tools/perf/windows_paired_perf.py`) (AC3, AC4)
- **Scenario 1: `desktop-standby`（`native-desktop`, pane 0, WebView closed）**:
  - Rust: `soda-desktop-assistant-win.exe portrait` を隔離 `LOCALAPPDATA`/`USERPROFILE`/`APPDATA` 環境変数で起動し（`portrait` は `--config` を受け付けず環境変数で隔離する）、Win32 ウィンドウ表示確認後に `sample_windows.py` で 60s warmup + 180s @ 1s を採取し、終了時は `WM_CLOSE` で正常終了。
  - Node: `%TEMP%\soda-win-node-ref\source\packages\desktop-assistant` の Electron 45 Windows アプリを隔離 `APPDATA`/`LOCALAPPDATA`/`USERPROFILE` で通常起動し（WebView 閉・ペイン 0、不要なサンドボックス無効化フラグは付けず実使用フラグを `metadata.effectiveSettings` に記録）、ルート Electron PID 配下の全プロセスツリーを `sample_windows.py` で 60s warmup + 180s @ 1s 採取し終了。
  - 交互に 3 ラウンド（計 6 試行）採取し、`private-bytes` と `working-set` の 2 系統の `protocol.py` 準拠マニフェスト（計 4 マニフェスト）を生成して `protocol.py validate` を通す。
- **Scenario 2: `tui-client`（1・9・32 ペイン構成待機、132×43, scrollback 5000）**:
  - WSL2 側で対応する隔離サーバー（Rust: `target/release/soda serve`、Node: `/tmp/soda-node-reference-full/source`）を起動し、1・9・32 ペインを作成（132×43, scrollback 5000、既存 `linux_paired_product_total.py` と同一の 2 分木レイアウト）。
  - Windows 側で `soda-tui.exe --url <url> --pane <pane0> --cols 132 --rows 43`（既存 `scripts/smoke_windows_tui.py` のパターン流用）および Node `packages/tui/dist/main.js` を起動し、WSL2 サーバーの `127.0.0.1:<port>` へ接続して描画完了を確認する（1 ペイン構成は完全同条件、9・32 ペイン構成は Rust 側が単一ペイン attach 仕様である差を明記）。
  - `sample_windows.py` で Windows 側 TUI クライアント PID ツリーのみの `privateBytes`, `workingSetBytes`, `cpuPercent` を 60s warmup + 180s @ 1s 採取する（1・9・32 ペイン × 3 ラウンド交互 = 18 試行）。
- **Windows `server-tui` 比較**:
  - ハーネスおよび `test-result.md` / `docs/migration/performance.md` に「比較不成立（Rust `soda serve` は Linux/WSL2 専用のため Windows ネイティブサーバーが存在しない）」と明示記録する。
- **`--quick` モード**:
  - 事前スモーク用に 1 ラウンド・短時間（warmup 3s, 5 samples）で両シナリオの起動・採取・終了・fragment スキーマを高速確認する（`protocol.py validate` は 3 試行・60s warmup・180 サンプルを要求するため、単体試験の full-shape fixture および T3 正式マニフェストで検証する）。
