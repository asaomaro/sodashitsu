# 設計書: Linux X11 実機デスクトップ共有・操作・クリップボード・権限境界（T8.16.share / interact / clipboard / boundary）

## 1. Linux X11 ヘルパー（`crates/server/assets/desktop/linux-x11-helper.py`）（AC1）
- **起動・環境**:
  - サーバー（`worker.rs`）が `/usr/bin/python3 <tmpdir>/linux-x11-helper.py [--allow-clipboard]` として起動。`DISPLAY` はサーバー環境から継承、`WAYLAND_DISPLAY` は未設定。
  - `libX11.so.6` で `XOpenDisplay(None)` を確認し、ルートウィンドウの物理幅・高さを取得（失敗時は `{"type":"platform_failure","backend":"linux-x11","code":"unsupported"}` を出力して終了）。
- **プロトコル（既存 `helper.rs` / `worker.rs` 完全準拠）**:
  - 受信（stdin 1 行 JSON）:
    - `configure { options: { width, fps, quality }, allowInput, allowClipboard }`: GStreamer `ximagesrc use-damage=false ! videoconvert ! videoscale ! video/x-raw,width=<target_w>,height=<target_h> ! videorate drop-only=true max-rate=<fps> ! jpegenc quality=<q> ! appsink max-buffers=1 drop=true sync=false` パイプラインを構築・開始し、`ready`（`backend: "linux-x11"`, `title: "Linux / X11"`, `width`, `height`, `allowInput`, `allowClipboard`, `inputCapabilities`, `extendedInput: true`）を出力。
    - `heartbeat`: 受信時刻を更新（無応答 15 秒超過で安全終了）。
    - `ack { seq }`: インフライトフレーム確認。
    - `control { seq, enabled }`: `allowInput` が真かつ `enabled == true` のとき操作を有効化、`enabled == false` または `allowInput == false` 時は押下中キー／ボタンをすべて解放し `{"type":"control","seq":seq,"enabled":actual}` を返す。
    - `input { seq, input }`: `control` 有効時のみ `libXtst.so.6` で `pointer`（正規化 `0..1` 座標を `[0.0, 1.0]` にクランプして実ルート画素座標へ変換、`XTestFakeMotionEvent` / `XTestFakeButtonEvent`）・`wheel`（ボタン 4/5）・`key`（既存 `desktop_view.rs` 許可キーコード → X11 KeySym → `XKeysymToKeycode` + `XTestFakeKeyEvent`）・`text`（印字可能 ASCII 文字をシフト併用キー入力）を実行し、`{"type":"input_ack","seq":seq}` を返す。
    - `clipboard_control { enabled, generation }`: クリップボード許可状態と世代を更新。
    - `clipboard { id, generation, expiresAt, operation: "read"|"write", text? }`: `--allow-clipboard` かつ `clipboard_enabled` かつ `generation` 一致かつ期限内（`time.time()*1000 <= expiresAt`）の場合のみ、固定 argv `["/usr/bin/xclip", "-selection", "clipboard", "-o"]`（`stdout` を最大 64 KiB 読取・UTF-16 8192 文字上限・3 秒タイムアウト）または `["/usr/bin/xclip", "-selection", "clipboard", "-i"]`（`stdout=DEVNULL, stderr=DEVNULL` で背景選択保持子のパイプ閉塞を回避、3 秒タイムアウト）を実行し、`{"type":"clipboard_result","id":id,"ok":true,"text"?:str}` を返す。未許可・世代不一致・期限切れ・UTF-16 8192 超過・`xclip` 失敗時は `{"type":"clipboard_result","id":id,"ok":false}` を返す。
    - `release` / `stop` / stdin EOF: 押下中キー／ボタン解放、GStreamer パイプライン `NULL` 遷移、`XCloseDisplay` 後に即終了。
  - 出力（stdout 1 行 JSON）:
    - `frame`: `{"type":"frame","info":{"seq":seq,"width":w,"height":h,"format":"image/jpeg","captureMs":...,"encodeMs":...},"data":"<base64>"}`（フレーム未確認の間は 1 枚ずつフロー制御し、エンコード済み JPEG が 2 MiB または JSON 行が 3 MiB を超えるフレームは破棄して送信しない）。`platform_idle` は静止中の新規フレーム未到着時に 2 秒間隔で `{"type":"platform_idle","backend":"linux-x11","seq":last_seq,"counter":n}` を出力する。

## 2. サーバー＆Web バックエンド選択・許可リスト（AC1）
- **`crates/server/src/runtime/desktop_share/worker.rs`**:
  - `const X11_HELPER: &[u8] = include_bytes!("../../../assets/desktop/linux-x11-helper.py");` を追加。
  - `pub(super) fn native_platform() -> &'static str`: `std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some()` なら `"linux-x11"`、それ以外は `"linux-portal"`。
  - ヘルパー起動時は `native_platform() == "linux-x11"` のとき `linux-x11-helper.py` を一時ディレクトリへ `0o600` 書き出しして起動、それ以外は既存どおり `linux-portal-helper.py`（＋`linux-native-video.py`/`linux-native-audio.py`）を起動。
- **`crates/server/src/runtime/desktop_share/helper.rs`**:
  - `backend` 検証を `matches!(v.backend.as_str(), "linux-portal" | "linux-x11")` へ広げ、`Message::Ready` に `backend: String` を保持。
- **`crates/server/src/runtime/desktop_share.rs`**:
  - `SettingsReply.native_platform` に `worker::native_platform()` を設定し、`ready` 転送時に `backend` フィールドをヘルパー応答どおり転送。
- **Web (`web/`)**:
  - `web/src/desktop-settings.ts`、`web/adopted/packages/protocol/src/{desktopNativePlatform.ts,desktop.ts}`、`web/adopted/packages/web/src/components/{RemoteDesktopWindow.vue,DesktopSettings.vue}`、`web/adopted/packages/client-core/src/desktop/DesktopSourceIdle.ts` で `"linux-x11"` を `"linux-portal"` と同様に許可し、`npm run build` + `npm test` で `web/dist` を更新。

## 3. 実機 X11 + Chromium E2E スモーク（`scripts/smoke_desktop_share_x11.py`）（AC1, AC2）
- 隔離 `soda serve`（`DISPLAY=:98`, `WAYLAND_DISPLAY` 除去, `umask 077`, `0700`）＋実 GTK3 ターゲット窓（`DISPLAY=:98` 上に大きな `Gtk.Entry` を配置し、実クリック＆キー入力を受信した文字列をファイルへ出力）を用意:
  1. 未認証境界: `GET /api/v1/desktop-settings`, `POST /api/v1/desktop-settings`, `GET /api/v1/desktop-share` が 401 拒否。
  2. 設定＆CAS: `GET /api/v1/desktop-settings` が `nativePlatform == "linux-x11"` を返し、`POST` で `enabled=true, allowInput=true, allowClipboard=true` を保存、旧 `expected_revision` 再送は 409 競合拒否。
  3. 共有閲覧（`T8.16.share`）: `/api/v1/desktop-share` WS へ接続し `ready`（`backend == "linux-x11"`）とバイナリー JPEG フレームを受信（先頭 2 バイト長＋ヘッダー JSON＋有効 `FFD8..FFD9` JPEG バイト）。
  4. 実操作（`T8.16.interact`）: `control(enabled=true)` → `control` 確認後、ターゲット GTK `Entry` 中央への実ポインター移動＋クリック＋`KeyH`/`KeyI` 入力 → `input_ack` 受信＆ターゲット窓が実文字列 `"hi"` を受信したことを確認。
  5. 実クリップボード（`T8.16.clipboard`）: `clipboard_control(enabled=true)` → `clipboard(write, "X11_CLIP_日本語_OK")` → `xclip -o -selection clipboard` で一致確認 → `xclip -i` で `"HOST_TO_VIEWER_42"` を設定 → `clipboard(read)` で一致確認。
  6. 権限変更＆切断（`T8.16.boundary`）: `POST /api/v1/desktop-settings` で `enabled: false` へ変更 → ライブ WS が即時切断され、`linux-x11-helper.py` 子プロセスが 0 になることを確認。さらに `enabled: true, allowInput: false, allowClipboard: false` へ変更し、再接続後の `ready` が `allowInput == false && allowClipboard == false` であること、および `control(enabled=true)` が `enabled == false`（またはエラー）で拒否され、`clipboard_control(enabled=true)` / `clipboard` 要求も拒否されることを確認。
  7. 実 Chromium Vue 確認: Playwright Chromium で現行 Vue へログインし、設定画面のデスクトップ共有設定とリモートデスクトップ窓の実フレーム表示（`pageErrors == 0`）を確認。

## 4. 台帳・標準スモーク・レビュー（AC3）
- `docs/migration/progress.json` の `T8.16.share`, `T8.16.interact`, `T8.16.clipboard`, `T8.16.boundary`（`4/5`）のみを `accepted` に同期（`T8.16.audio` は `remaining` 維持）。
- `docs/migration/progress.md`・親台帳を更新し、`migration-progress.py --check --previous`・`aidev smoke`（17/17）・独立最終レビュー（`FINDINGS: 0`）・`aidev verify --strict` を通す。
