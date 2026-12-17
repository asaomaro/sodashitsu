# Test Result: 20261217-20261217-native-wayland-webview-input (`T10.02.wayland-input`)

- **対象 HEAD**: `c0e498af`（ブランチ `feature/native-wayland-webview-input`）
- **配布バイナリ SHA-256**:
  - `target/release/soda`: `f75c67050e7804c39ce2ca3267404b6fe0228bcef01f8d10e81a5399dbd20e0d`
  - `target/release/soda-desktop-webview`: `92837f94ed34b614619a9276d2382fe52e8009fcf61e7d4c1c84f9d17cce500c`

## 1. 修正前負対照（回帰テスト）
- **コマンド**: `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui clipboard::tests::accepts_right_aligned_single_digit_wayland_seat_global`
- **結果**: exit `101`（期待通り FAIL）
- **生出力抜粋**:
  ```
  thread 'clipboard::tests::accepts_right_aligned_single_digit_wayland_seat_global' panicked at crates/tui/src/clipboard.rs:463:9:
  assertion `left == right` failed
    left: None
   right: Some((9, "seat0"))
  ```

## 2. 修正後 Rust フォーマット・単体試験
- **コマンド**: `rustfmt --edition 2024 --check crates/tui/src/clipboard.rs && CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui clipboard`
- **結果**: exit `0`（`13 passed; 0 failed`、`accepts_right_aligned_single_digit_wayland_seat_global` PASS 含む）

## 3. 実 Wayland WebView（Sway 1.9 + IBus/Mozc および非 Sway `labwc 0.7.1`）スモーク試験
- **コマンド**: `python3 scripts/smoke_desktop_webview_wayland_input.py target/release/soda target/release/soda-desktop-webview`
- **結果**: exit `0`（24s）
- **確認内容**:
  - **Part 1 (Sway 1.9 headless, `GDK_BACKEND=wayland`, `GTK_IM_MODULE=ibus`, `DISPLAY` 未設定)**:
    - `soda-desktop-webview` 起動・AT-SPI ログイン・xterm フォーカス・`"画像を貼り付け"` 有効確認
    - `ibus engine xkb:us::eng` で `'a'` が実 PTY へ到達
    - `ibus engine mozc-jp` で `nihon ` 変換中（preedit）に DOM `compositionstart` / `compositionupdate('日本')` が発火し、`compositionend` 未発火・実 PTY へ未漏洩（`received == b'a'`）
    - `Return` 確定時に DOM `compositionend('日本')` が 1 回のみ発火し、実 PTY へ `a日本` が単一 `(pane_id, run_id)` へ到達（余分な `\r` なし）
    - `wl-copy --type image/png` + `"画像を貼り付け"` で PNG バイト一致保存・PTY パス送信・`'z'` 入力・通常閉鎖（WebKit 子プロセス回収・exit 0）・閉鎖後 `POST1` で同一ペイン継続を確認
    - 出力: `ok Part 1 (Wayland Sway + IBus/Mozc WebView): preedit isolated, 日本 committed once, Wayland PNG pasted, pane live after exit`
  - **Part 2 (非 Sway `labwc 0.7.1` headless, `GDK_BACKEND=wayland`, `DISPLAY` 未設定)**:
    - `wayland-info` で単一座席 `seat0`（global ID `9`、右寄せ `name:  9`）確認
    - `soda-desktop-webview` 起動・ログイン・`'k'` 入力→実 PTY 到達・`wl-copy --type image/png` + `"画像を貼り付け"` で PNG バイト一致保存・PTY パス送信・通常閉鎖（exit 0）・閉鎖後 `POST2` で同一ペイン継続を確認
    - 出力: `ok Part 2 (non-Sway Wayland labwc 0.7.1 WebView): single-seat verified, key & Wayland PNG pasted, pane live after exit`

## 4. 台帳同期・`aidev smoke`・`verify --strict`
- `python3 scripts/migration-progress.py` で `docs/migration/progress.md` の生成区間を更新し、`python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-wayland-webview-input.json`: exit `0`（`OK: 受入重み 63.56/67 (94.9%）、完全受入 51/67 (76.1%)。行内訳: 完全 51、部分 16、未受入 0。段階: 受入済み 204/225 件`）
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`: exit `0`（`smoke: pass (exit 0, 17 本)`、4m49s）
