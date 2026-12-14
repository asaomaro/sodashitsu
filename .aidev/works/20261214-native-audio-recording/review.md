# レビュー記録: ネイティブ窓で録音して確認・保存または停止する（T10.03.audio-recording）

## 独立最終レビュー（R1 → R2）
- **対象**: `feature/native-audio-recording` vs `main` (`497213e0`)＋T3 更新一式
- **R1 指摘**:
  - `[must]` `crates/desktop-assistant/src/audio_recording.rs`: `WaveInGuard` が `waveInPrepareHeader` / `waveInAddBuffer` ループ後に構築されており、途中失敗時に先行準備済みヘッダーの `waveInReset` / `waveInUnprepareHeader` が抜ける可能性。
- **R1 修正・再検証**:
  - `WaveInGuard` を `waveInOpen` 直後（`prepared_count: 0`）で構築し、各 `waveInPrepareHeader` 成功ごとに `prepared_count = idx + 1` を記録、`Drop` で `waveInReset` → `0..prepared_count` の `waveInUnprepareHeader` → `waveInClose` を必ず実行するよう修正。
  - Windows MSVC 単体テスト＆リリース再ビルド（`soda-desktop-recorder.exe`, SHA-256 `dbcdf7653dbdf1ac8ace0de163b2b597bd7bddfd78db6fb5909aa55a9af93032`）および実機スモーク（`scripts/smoke_audio_recording.py`）を再実行し全項目通過。
- **R2 再レビュー結果**:
  - MUST: 0
  - SHOULD: 0
  - `WaveInGuard` RAII 解放順序・更新後 SHA-256・実機証跡および台帳整合を確認。

FINDINGS: 0
