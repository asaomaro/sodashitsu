# 要件定義: Windowsで画面取得する（T10.03.windows-capture）

## 目的
Windows 11（`x86_64-pc-windows-msvc`）上のネイティブ画面取得バイナリー `soda-desktop-screenshot.exe` を実装・実機検証し、利用者が Windows のモニター一覧から対象画面を選び、1 時点を一度だけ取得・プレビュー確認して PNG 保存（または取消・正常終了）できることを確かめ、親台帳 `T10.03.windows-capture` を受け入れる。

## 対象範囲
- **共有取得コア拡張**: `crates/desktop-assistant/src/screenshot.rs` の有界 PNG エンコード・30 秒選択期限・1 回限定取得・世代/対象一致検査を Windows 仮想画面座標（負の `x`/`y` を許容するマルチモニター配置を含む）へ対応させ、Linux X11 の既存挙動を壊さない。
- **Windows ネイティブ画面取得バイナリー**: `crates/desktop-assistant` に `native-windows-capture` feature と `[[bin]] name = "soda-desktop-screenshot"`（`src/screenshot_main.rs`）を追加する。
  - ログイン・サーバー接続不要で起動し、Win32 ネイティブウィンドウ（タイトル `"画面取得"`）に実モニター一覧（`EnumDisplayMonitors` + `GetMonitorInfoW`、物理画素寸法と主モニター表示）、`"一覧を更新"`・`"取得"`・`"PNGを保存…"`・`"閉じる"` ボタン、状態表示、および取得済み画像のプレビュー領域を表示する。
  - 起動・一覧表示・更新・取得前取消では 0 回取得とし、明示の `"取得"` で 30 秒期限内かつモニター構成未変更の選択対象を 1 回だけ GDI（`BitBlt` + `GetDIBits`）で取得する。自身のウィンドウは `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`（および取得時の非表示フォールバック）により取得画像へ混入させない。
  - 上限は Linux 版と同じく一辺 8192 画素、合計 16,777,216 画素、PNG 8 MiB とし、超過・期限切れ・モニター変更時は理由を表示して新規ファイルを作成しない。
  - プレビュー画像はメモリ内のみに保持し、外部プロセス・ネットワーク・状態ファイルへ書き出さない。取消・`WM_CLOSE`・`"閉じる"` 時は未保存画像を破棄して終了コード `0` で終了する。
  - 保存確定時は `create_new(true)` で 1 回だけ書き込み、既存ファイルを上書きせずバイト列をそのまま保持する。
- **検証・ドキュメント・台帳**:
  - Windows MSVC 単体テスト + Linux 回帰単体テスト + Windows 11 実機 GUI スモーク（`scripts/smoke_windows_screenshot.py`）を実施する。
  - `docs/desktop-assistant.md` に Windows 11 画面取得のビルド・利用手順・境界を追記する。
  - `docs/migration/progress.json` の `T10.03.windows-capture` のみを `accepted` に同期し、`docs/migration/progress.md`・親台帳を更新する。

## 非対象範囲
- Linux Wayland 画面取得（`T10.03.wayland-capture`）、macOS 画面取得（`T10.03.macos-capture`）、録音（`T10.03.audio-recording`）、素材取り込み（`T10.03.materials`）、OS 読み上げ（`T10.03.os-speech`）。
- 立ち絵・会話・通知・設定の Windows ネイティブ UI（`T10.01.windows`）。
- 既存 Linux X11 `soda-desktop-assistant screenshot` の動作変更や旧互換処理。

## 受け入れ基準（AC）
- [ ] AC1: **CLI 境界とモニター一覧（0 回取得）**: `soda-desktop-screenshot.exe --help` が終了コード `0`、不正引数が終了コード `2` を返すこと。ログイン不要で Win32 ウィンドウ `"画面取得"` が起動し、実機のモニター名・物理寸法が表示され、起動・一覧表示・`"一覧を更新"`・未取得のままの `"閉じる"` / `WM_CLOSE`（exit 0）では画面取得が行われない（0 回）こと。
- [ ] AC2: **30 秒期限・1 回限定・モニター変更・上限境界（単体テスト）**: 30 秒期限切れ（`Error::Expired`）、モニター構成/寸法変更（`Error::Changed`）、同一選択の 2 回目取得（`Error::Used`）、負座標を含むマルチモニター範囲検査、一辺 8192 画素超・合計 16,777,216 画素超（`Error::Bounds`）、PNG 8 MiB 超（`Error::PngLimit`）、および既存ファイル上書き拒否（既存内容保持）を Rust 単体テスト（Windows MSVC および Linux 回帰）で確認すること。
- [ ] AC3: **実機 Windows 11 取得・プレビュー・自窓非混入・保存・既存保護・取消終了**: Windows 11 実機で `"画面取得"` ウィンドウから明示の `"取得"` を実行して 1 回取得・プレビュー表示され、`"PNGを保存…"` で有効な PNG（ヘッダー・物理寸法・非空画素）が新規作成されること。既存ファイルを指定した場合は上書きせず元のバイト列が保持されること。取得せずに閉じた場合はファイルを作成せず exit `0` で終了すること。
- [ ] AC4: **ドキュメント・標準スモーク・台帳整合**: `docs/desktop-assistant.md` に Windows 11 画面取得を追記し、`cargo fmt -p sodashitsu-desktop-assistant -- --check`、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、`./scripts/aidev verify --strict` が通過すること。
