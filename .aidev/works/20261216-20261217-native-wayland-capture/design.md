# Design: 20261216-20261217-native-wayland-capture (`T10.03.wayland-capture`)

## 1. コア検証ロジック (`crates/desktop-assistant/src/screenshot.rs`) (AC1)
- `Error` に `Cancelled`（ポータル取消）と `Denied`（権限拒否／ポータル利用不可）を追加する。
- `DisplayBackend::{X11, Wayland}` および `pub fn linux_backend(display_type: &str) -> Result<DisplayBackend, Error>` を追加し、既存の `x11_backend()` は X11 専用判定として維持する。
- `pub fn validate_dimensions(width: u32, height: u32) -> Result<(), Error>` を公開し、既存の `MAX_SIDE = 8192`・`MAX_PIXELS = 16_777_216` 上限を Wayland 取得画像にも適用する。
- `pub fn validate_portal_response(response_code: u32, uri: Option<&str>) -> Result<PathBuf, Error>`:
  - `1` → `Err(Error::Cancelled)`、`2` → `Err(Error::Denied)`、`!= 0` → `Err(Error::Read)`。
  - `0` → `uri` は `"file:///"`（空 authority）または `"file://localhost/"` のみを許可し、非空かつ `localhost` 以外の authority（例: `file://host/path`）を拒否する。先頭の `"file://localhost"` または `"file://"` を除去して先頭 `/` を保持し、パーセントデコード（不正・途切れ `%` や非 16 進を拒否）後のバイト列に NUL がなく UTF-8 かつ絶対パスであることを検証して `PathBuf` を返す。

## 2. Wayland ポータル統合 (`crates/desktop-assistant/src/linux/screenshot_window.rs`) (AC2)
- `CaptureBackend` enum を導入する:
  - `CaptureBackend::X11(gdk::Display)`: 既存の X11 2 本目接続・モニター一覧・`ServerGrab`・`physical_root_crop` をそのまま維持。
  - `CaptureBackend::Wayland`: XDG Desktop Portal (`org.freedesktop.portal.Screenshot`) 経由で取得。
- **UI 状態と連続取得のライフサイクル**:
  - Wayland 時、`reload()` はコンボボックスに `"Wayland ポータル（権限・範囲を選択）"` の 1 項目を追加して選択し、`status` に `"「取得」を押すと Wayland ポータルで権限と対象を選びます。"` を表示する。
  - `controls()` では、Wayland 時に `has_sources = true`（`listing.sources` に依存しない）とし、`capture` は `enabled && has_sources`、`refresh` は `enabled && is_x11` とする。
  - `begin_capture()` は `listing.sources` を参照する前に `CaptureBackend` で分岐する。Wayland 完了時（成功・拒否・取消のいずれでも）は `self.sources` をクリアせず、再試行・再取得のために `取得` ボタンを再有効化する。
  - `capture_message()` は `Error::Unsupported` を `"スクリーンショットの取得はX11またはWaylandで利用できます。"` とし、`Error::Cancelled` に `"Wayland ポータルでの取得を取り消しました。"`、`Error::Denied` に `"Wayland ポータルでの画面取得が許可されませんでした。"` を返す。
- **非同期 D-Bus ポータル呼び出しと単一クリーンアップ経路（`gtk::gio`、新規クレート不要）**:
  - `Window` に `portal_seq: Cell<u64>` および `pending_portal: RefCell<Option<PendingPortal>>`（`seq`, `connection: gio::DBusConnection`, `signal_id: Option<gio::SignalSubscriptionId>`, `timeout_id: Option<glib::SourceId>`, `cancellable: gio::Cancellable`）を持たせる。
  - すべての終端経路（`Response` シグナル受信・60 秒タイムアウト・`call_future` エラー・`close()`）を単一の冪等ヘルパー `settle_portal(seq, result)` / `cancel_pending_portal()` に集約し、`signal_unsubscribe`・`timeout_id.remove()`・`cancellable.cancel()` を漏れなく実行する（古いタイムアウトが後続の取得を中断しないよう `seq` で照合する）。
  - `begin_capture()` で Wayland の場合、`activity = Activity::Capturing` にし、ウィンドウを隠して `gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)` でセッションバスを取得する。
  - 一意な `handle_token`（`soda_shot_<pid>_<seq>`）を生成し、呼び出し元バス名（`:1.42` → `1_42`）から期待リクエストパス `/org/freedesktop/portal/desktop/request/<sender>/<token>` を算出して、呼び出し前に `Response` シグナルを購読する。
  - `call_future` で `org.freedesktop.portal.Screenshot.Screenshot("", {"handle_token": token, "interactive": true, "modal": true})` を呼び出し、返却パスが `expected_path` と異なる場合は旧 `signal_id` を即座に購読解除してから返却パスを再購読する。
  - `close()` が `Activity::Capturing` 中に呼ばれた場合は `cancel_pending_portal()` で即座に購読解除・タイマー解除・`Cancellable::cancel()` を行ってから終了する。
- **安全なファイル読取りと展開ボム対策**:
  - `Response(u32, a{sv})` を `validate_portal_response(code, uri)` で検証し、得られた `PathBuf` を `nix::fcntl::OFlag::{O_NOFOLLOW, O_NONBLOCK}` 付きで読み取り専用オープンする（FIFO ハング・symlink 追従を防止）。
  - `metadata().is_file()` を確認し、`file.take(32 * 1024 * 1024 + 1)` で TOCTOU 安全に上限 32 MiB 以内のバイト列を読み込む（超過時は `Error::PngLimit`）。
  - `gdk_pixbuf::PixbufLoader` へ 8 KiB チャンク単位で流し込み、`size-prepared` コールバックで `width <= 0 || height <= 0 || validate_dimensions(w, h).is_err()` を検知した場合はエラーを記録した上で `loader.set_size(1, 1)` を呼んで過大メモリ確保を防ぎ、即座にチャンクループを中断する。
  - `loader.close()` 後に `pixbuf.bits_per_sample() == 8`・`colorspace() == Colorspace::Rgb`・`validate_dimensions(w, h)` を再確認し、既存の `prepare_image()`（プレビュー縮小＋`encode_png` 8 MiB 上限）へ渡す。
  - プレビュー表示・`破棄`・`PNGを保存…`（`CreateOnly` 原子保存）は既存 X11 と完全に同一経路を共有する。

## 3. 実 Wayland スモーク検証 (`scripts/smoke_desktop_wayland_screenshot.py`) (AC3)
- 隔離 `dbus-run-session` + `/tmp/soda-wayland-tools` の実 `sway 1.9` headless（`WAYLAND_DISPLAY=wayland-1`、`GDK_BACKEND=wayland`、`GTK_USE_PORTAL=0`、`GTK_A11Y=atspi`）を起動する（`GTK_USE_PORTAL=0` により `GtkFileChooserNative` が `FileChooser` ポータルではなくインプロセス GTK ダイアログを開き、AT-SPI で駆動できるようにする）。
- 隔離セッションバス上に `org.freedesktop.portal.Desktop`（`org.freedesktop.portal.Screenshot`）をホストする試験ハーネス（Python `gi.repository.Gio`）を起動し、呼び出し順に以下を返す:
  1. 1 回目: `Response(2, {})`（権限拒否）→ ステータスに `"許可されませんでした"`、`保存`/`破棄` 無効、`取得` は引き続き有効。
  2. 2 回目: `Response(1, {})`（ユーザー取消）→ ステータスに `"取り消しました"`、`保存`/`破棄` 無効、`取得` は引き続き有効。
  3. 3 回目: 実 `/tmp/soda-wayland-tools/usr/bin/grim` でライブ `sway` 出力の PNG を撮影し `Response(0, {"uri": "file://..."})` → プレビュー表示・`保存`/`破棄` 有効 → `破棄` ボタン押下でプレビュー消去。
  4. 4 回目: 再度実 `grim` PNG を撮影して取得 → 既存ファイルへの保存が非上書き拒否されることを確認 → 新規パスへ `CreateOnly` 保存して有効 PNG バイトを検証 → ウィンドウを閉じて exit 0。
- 注: 既存の `scripts/smoke_desktop_screenshot.py` に Wayland を `UNSUPPORTED` とみなす旧検証がある場合は、Wayland 対応に合わせて整合を確認・記録する。

## 4. 記録・台帳同期・統合 (AC4)
- `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui screenshot` および `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant`。
- `scripts/smoke_desktop_wayland_screenshot.py target/release/soda-desktop-assistant` 実行。
- `docs/desktop-assistant.md`、`docs/migration/progress.json`/`progress.md`、親 `tasks.md` 更新。
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` + 独立最終レビュー `FINDINGS: 0` + `./scripts/aidev verify --strict` 通過後、`main` マージ & push。
