# レビュー記録: Linux X11 実機デスクトップ共有・操作・クリップボード・権限境界（20261214-native-desktop-share-x11）

## 独立最終レビュー R1（`4a039dec-0907-435b-981f-55573d0a8fb7`）
- **結果**: `FINDINGS: 4`（MUST 2・SHOULD 2・NIT 3）
- **指摘と対応**:
  1. **MUST-1**: `scripts/smoke_desktop_share_x11.py` の `verify_chromium_vue()` が `DesktopSettings` 表示と `RemoteDesktopWindow` 接続・フレーム描画を未検証だった → サイドバーメニュー経由で `DesktopSettings`（`#settings-desktop-sharing`・`画面共有を許可`）を検証し、`ViewerTabBar` 経由で `RemoteDesktopWindow` を起動して `[data-native-platform]`（`Linux / X11`）と `<canvas>` 実フレーム描画（`1280x800`）・`pageErrors: 0` を検証するよう強化。あわせて `/desktop-view` 静的ルート欠落を `crates/server/src/runtime/{assets.rs,http.rs}` で修正。
  2. **MUST-2**: 未認証 WS `/api/v1/desktop-share` 401 および `allowInput: false` 時の `control(enabled=true)` 拒否が未検証だった → 両方を `smoke_desktop_share_x11.py` に追加して検証。
  3. **SHOULD-3**: `linux-x11-helper.py` の `clipboard_read()`/`clipboard_write()` がタイムアウト時に `xclip` を回収せず、読み取りが有界でなかった → `select.select` + `os.read` による `MAX_CLIPBOARD_READ_BYTES`/期限付き有界読み取りと `finally` の `_reap_proc()` 確実回収へ修正。
  4. **SHOULD-4**: `linux-x11-helper.py` が `release` でヘルパーを終了していた → `release` は `return True`（入力解除のみ）、`stop` のみ `return False` へ分離。
  5. **NIT 5–7**: `linux-x11-helper.py` の docstring 更新・不要 `import io` 削除・シフト記号入力対応、`worker.rs::native_platform()` の空文字除外を反映。
- **再検証**: `target/release/soda` 再ビルド（SHA-256 `cd4479ca...`）、強化版 `smoke_desktop_share_x11.py` PASS、`smoke_web_design_parity.mjs` PASS。

## 独立最終再レビュー R2（`58eccef9-c800-4d05-acf2-ce5e4b065613`）
- **結果**: **`FINDINGS: 0`**（MUST 0・SHOULD 0・NIT 0）
- **判定**: 受入可（`T8.16.share`, `T8.16.interact`, `T8.16.clipboard`, `T8.16.boundary` = `4/5` 受入、`T8.16.audio` は `remaining` 維持）。
