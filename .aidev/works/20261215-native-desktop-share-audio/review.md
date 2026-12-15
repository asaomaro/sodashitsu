# レビュー記録: Linux X11 実機デスクトップ共有のシステム音声配信・停止（20261215-native-desktop-share-audio）

## 独立最終レビュー R1（`429a573e-00e5-4f11-944d-b485f78238df`）
- **結果**: `FINDINGS: 2`（MUST 1・SHOULD 1・NIT 3）
- **指摘と対応**:
  1. **MUST-1**: `crates/server/src/runtime/desktop_share.rs` が `!state.audio_capable()` 下での `audio_control { enabled: false }` をヘルパーへ転送していたため、`linux-portal` で未知コマンド失敗を起こす恐れがあった → `state.audio_control(enabled)` でフェーズ検証したうえで、`!state.audio_capable()` 時は `enabled: true/false` ともサーバー側で短絡し（`unavailable` / `stopped`）`worker` へ送らないよう修正。`smoke_desktop_share_audio.py` にも `allowAudio: false` 下の `audio_control(false)` 検証を追加。
  2. **SHOULD-1**: `crates/server/assets/desktop/linux-x11-helper.py` の `select` ループで `audio_proc` 置換後に旧 `audio_fd` を読む恐れがあった → `selected_audio_proc = audio_proc` を `select` 前にスナップショットし、`audio_proc is selected_audio_proc` で保護。
  3. **NIT 1–3**: `stop_audio(notify=False)` で `stopped` 二重送出解消、`_reap_proc` での `proc.stdout.close()` 明示追加、`RemoteDesktopWindow.vue` でサーバー駆動 `stopped`/`unavailable` 時の `stopDirectAudioPlayer()` 呼び出し追加。
- **再検証**: `web`＋`soda` 再ビルド（SHA-256 `59b2dec5ab7ae40a382565ab7be155d029a9a17605e9b26af69fd7693c095975`）、`smoke_desktop_share_audio.py` PASS（`pcm_peak=4096, chunksReceived=4, pageErrors=0`）、`smoke_desktop_share_x11.py` PASS。

## 独立最終再レビュー R2（`e5947c9a-7146-459e-8435-ae8873bb56e8`）
- **結果**: **`FINDINGS: 0`**（MUST 0・SHOULD 0・NIT 0）
- **判定**: 受入可（`T8.16.audio` 受入 → **`T8.16` 全 5/5 完全受入**）。
