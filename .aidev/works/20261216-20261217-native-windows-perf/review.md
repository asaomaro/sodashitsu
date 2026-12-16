# Independent Final Review: 20261216-20261217-native-windows-perf (`T11.02.windows`)

- **Reviewer**: Independent fresh-context reviewer (`d8958876-0f2e-464c-a0ac-9d4874fc0b9d`)
- **Target**: `.aidev/works/20261216-20261217-native-windows-perf/*`, `tools/perf/{sample_windows.py,windows_paired_perf.py,test_windows_paired_perf.py}`, `evidence/formal-windows-{desktop-standby,tui-client}.json.gz`, `docs/migration/{performance.md,progress.json,progress.md}`, `.aidev/works/20261115-native-sodashitsu/tasks.md`
- **Verdict**: **PASS (`FINDINGS: 0`)**

## Audit Summary
1. **Work Docs (`requirements.md`, `design.md`, `tasks.md`, `test-result.md`)**: 2026-12-16 利用者判断・AC1〜AC4 と整合。`win_power_mode()` の日本語 Windows Shift-JIS フォールバックと前後 `powercfg /getactivescheme` 実測（Balanced `381b4222-f694-41f0-9685-ff5bb260df2e`）も透明に記録。
2. **Collector & Harness (`sample_windows.py`, `windows_paired_perf.py`, `test_windows_paired_perf.py`)**: Win32 x64 `PROCESSENTRY32W` / `PROCESS_MEMORY_COUNTERS_EX` 構造体レイアウト正確、読み取り専用アクセス（`PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ`）、PID + `CreationTime` 再利用検査、1コア=100% CPU% 算出、`sleep_until_ns` デッドライン補償すべて適切。単体試験 **21/21 PASS**。
3. **On-Disk Evidence Re-verification**:
   - `evidence/formal-windows-desktop-standby.json.gz` (SHA-256 `34699d2927c184f559ac7f895a1606e530c8f3db22ab2bce5c86f616c77c1f62`): 6/6 試行 `failure=0`, `scheduleErrors=0`, `beforePids == afterPids`, 全 4 マニフェスト `protocol.validate()` `validRecord=True, eligibleRecord=True, failures=0`。Private Bytes 1.40 vs 144.75 MiB (0.0097×), Working Set 9.92 vs 380.10 MiB (0.0261×), CPU 0.000% vs 0.107% — 独立再計算と完全一致。
   - `evidence/formal-windows-tui-client.json.gz` (SHA-256 `478c933096d34b5536b095cfc9b117d0013292d8f696c6b93371c6f3f5b29f4e`): 18/18 試行 `failure=0`, `scheduleErrors=0`, `beforePids == afterPids`。1p 1.37 vs 84.93 MiB (0.0161×) / 9p 1.35 vs 87.95 MiB (0.0154×) / 32p 1.50 vs 94.98 MiB (0.0158×)、CPU 0.000〜0.006% — 独立再計算と完全一致。
4. **Equivalence & `server-tui` Disclosure**: Windows `server-tui` 比較不成立および 9p/32p TUI の単一ペイン attach 差を JSON・`test-result.md`・`performance.md`・台帳すべてに明記。
5. **Migration Ledgers**: `progress.json` の既存 `note` 不変更、`status: "accepted"`、`progressNote` および親 `tasks.md` 整合。

## Findings
- **Must / Should**: 0 件
- **Nit**: `windows_paired_perf.py` の `win_power_mode()` は将来の任意改善として `errors="replace"` を渡すと日本語 Windows でも JSON へ直接 `Balanced` を記録できる（非ブロッキング）。

FINDINGS: 0
