# Decisions: 20261217-20261217-native-wayland-webview-input (`T10.02.wayland-input`)

## D1: `single_wayland_seat` の `wayland-info` 右寄せ `%2u` global ID 修正
- **事実**: 実 `labwc 0.7.1` の `wayland-info` は `interface: 'wl_seat', version:  8, name:  9` のように global ID を `%2u` 右寄せ（1 桁時は先頭空白付き `" 9"`）で出力する。既存 `crates/tui/src/clipboard.rs::single_wayland_seat` は `.rsplit_once(", name: ")?.1.parse()` で空白をトリムしておらず、`labwc` 上で `None` を返し Wayland 画像貼付が無言失敗していた。
- **判断**: `lines.next()?.rsplit_once(", name: ")?.1.trim().parse().ok()?` とし、修正前負対照テスト `accepts_right_aligned_single_digit_wayland_seat_global`（修正前 FAIL → 修正後 PASS）を追加した。

## D2: 純 Wayland IBus/Mozc 検証での単一仮想キーボード維持
- **事実**: `wtype` を preedit 途中で終了させると仮想キーボード破棄に伴う `wl_keyboard.keymap` 更新が発生し、GTK/IBus が preedit を強制確定させる。
- **判断**: `scripts/smoke_desktop_webview_wayland_input.py` では単一の `wtype` プロセスで `"nihon "` → preedit 保持中（2000ms）に DOM `compositionstart` / `compositionupdate('日本')`・非 `compositionend`・PTY 未漏洩を検証 → `-k Return` で確定、という実ユーザー操作と同一の単一キーボード寿命で検証する。

## D3: 非 Sway コンポジタ（`labwc 0.7.1`）のヘッドレス隔離起動
- **判断**: `labwc 0.7.1` は XWayland 初期化時に `/tmp/.X11-unix` の sticky bit (`01777`) を要求するため、`unshare --user --map-current-user --keep-caps --mount --propagation private` で隔離ディレクトリを `/tmp/.X11-unix` へ bind mount して非 root で安全にヘッドレス起動する。
