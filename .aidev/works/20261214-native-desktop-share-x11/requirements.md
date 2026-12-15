# 要件定義: Linux X11 実機デスクトップ共有・操作・クリップボード・権限境界（T8.16.share / interact / clipboard / boundary）

## 目的
既存の Rust リモートデスクトップ共有基盤（`crates/server/src/runtime/desktop_share/`・`crates/protocol/src/desktop_view.rs`・`web/` の `DesktopSettings.vue` / `RemoteDesktopWindow.vue`）に対し、Wayland/Portal 非稼働の純 X11 環境（`DISPLAY` 有効・`WAYLAND_DISPLAY` 未設定、Xvfb `:98` 等）で動作する Linux X11 ヘルパー（`linux-x11-helper.py`）とバックエンド識別（`linux-x11`）を追加し、実 X11 画面の共有閲覧・ポインター／キーボード操作・クリップボード受け渡し・権限変更と切断を一気通貫で検証・受入する。既存の `linux-portal-helper.py` および Node 互換非混入方針は維持する。

## 対象範囲
- **Linux X11 ヘルパー (`crates/server/assets/desktop/linux-x11-helper.py`)**:
  - 既存 `linux-portal-helper.py` と同一の改行区切り JSON プロトコル（`configure`, `heartbeat`, `ack`, `control`, `input`, `clipboard_control`, `clipboard`, `release`, `stop` / `ready`, `frame`, `control`, `input_ack`, `clipboard_result`, `platform_idle`, `platform_failure`）を実装する。
  - **実画面取得（`T8.16.share`）**: GStreamer `ximagesrc`（`DISPLAY` 参照、`videoconvert`・`videoscale`・`videorate`・`jpegenc`・`appsink`）で実 X11 ルート画面を JPEG 化し、`frame` を配信する。
  - **実操作（`T8.16.interact`）**: `ctypes` による `libX11.so.6` + `libXtst.so.6`（`XTestFakeMotionEvent`, `XTestFakeButtonEvent`, `XTestFakeKeyEvent`, `XKeysymToKeycode`）でポインター移動・クリック・ホイール・キー・ASCII テキスト入力を実 X11 へ注入する。`control` が有効な間のみ入力を受け付け、`control(false)`・`release`・`stop` 時に押下中キー／ボタンを確実に解放する。
  - **実クリップボード（`T8.16.clipboard`）**: `--allow-clipboard` 付与かつ `clipboard_control(enabled=true)` かつ有効 `generation`/`expiresAt` の場合のみ、有界（UTF-16 8192 文字上限・タイムアウト付き）で X11 `CLIPBOARD` 選択領域（`xclip` 固定 argv、シェル非経由）を読み書きし、`clipboard_result` を返す。
- **サーバー・Web 許可リスト拡張**:
  - `crates/server/src/runtime/desktop_share/{worker.rs,helper.rs,../desktop_share.rs}`: `DISPLAY` 有効かつ `WAYLAND_DISPLAY` 未設定の純 X11 環境で `linux-x11-helper.py` を起動し、`backend` / `nativePlatform` として `"linux-x11"` を明示許可（`"linux-portal"` 動作は不変更）。
  - `web/src/desktop-settings.ts`, `web/adopted/packages/protocol/src/{desktopNativePlatform.ts,desktop.ts}`, `web/adopted/packages/web/src/components/{RemoteDesktopWindow.vue,DesktopSettings.vue}`, `web/adopted/packages/client-core/src/desktop/DesktopSourceIdle.ts`: `"linux-x11"` を `"linux-portal"` と並ぶ正規の Linux ネイティブバックエンドとして許可し、`web/dist` を再ビルドしてサーバーへ埋め込む。
- **権限境界・切断検証（`T8.16.boundary`）**:
  - 未認証 HTTP/WS 拒否（401）、`POST /api/v1/desktop-settings` の CAS `expected_revision` 検証、`allowInput: false` での入力拒否、`allowClipboard: false` でのクリップボード拒否、共有中の `enabled: false` 変更によるライブセッション即時切断とヘルパープロセス回収。

## 非対象範囲（明示）
- システム音声ストリーミング（`T8.16.audio` は次 work で個別設計・検証する）。
- macOS / Windows ホスト側の共有元（別範囲）。

## 受け入れ基準（AC）
- [ ] AC1: `linux-x11-helper.py`、サーバー（`desktop_share` / `helper` / `worker`）、および Web（`desktop-settings.ts` / `RemoteDesktopWindow.vue` / `DesktopSettings.vue`）が `cargo test --release --locked -p sodashitsu-server --lib desktop_share`、`web` ビルド＆Vitest、および `soda` リリースビルドを通過すること。
- [ ] AC2: `scripts/smoke_desktop_share_x11.py` が隔離 `soda serve`（`DISPLAY=:98`、Xvfb 実 X11）＋実 X11 ターゲット GTK 窓上で、(1) 未認証 401 境界、(2) `POST /api/v1/desktop-settings` による `enabled`/`allowInput`/`allowClipboard` 有効化と CAS 競合拒否、(3) `/api/v1/desktop-share` WS 経由の実 JPEG フレーム受信（有効 JPEG ヘッダー・非空画素）、(4) `control(true)` → 実 XTest クリック＆キー入力が X11 ターゲット窓のテキスト欄へ実到達すること、(5) X11 実クリップボードの `write` → `xclip -o` 一致および `xclip -i` → `read` 一致、(6) `allowInput: false` / `allowClipboard: false` / `enabled: false` 変更による権限反映・ライブ切断・ヘルパープロセス残留 0、および (7) 実 Chromium ブラウザーで現行 Vue の `DesktopSettings` 画面と `RemoteDesktopWindow` 接続描画（`pageErrors == 0`）を確認すること。
- [ ] AC3: `docs/migration/progress.json` の `T8.16.share`, `T8.16.interact`, `T8.16.clipboard`, `T8.16.boundary`（計 `4/5`）のみを `accepted` に同期（`T8.16.audio` は `remaining` 維持）、`docs/migration/progress.md`・親台帳を更新し、`migration-progress.py --check --previous`・`aidev smoke`（17/17）・独立最終レビュー（`FINDINGS: 0`）・`aidev verify --strict` を通過すること。
