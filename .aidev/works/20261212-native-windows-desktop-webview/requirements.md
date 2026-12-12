# 要件定義: Windowsの通常・専用WebView（T10.02.windows）

## 目的
Windows 11（`x86_64-pc-windows-msvc` + Microsoft Edge WebView2 Runtime）上で、ネイティブ WebView バイナリー `soda-desktop-webview.exe` をビルド・起動し、操舵室（通常 WebView）とエージェント端末（専用 WebView）の両モードが実機で動作することを受け入れる（親台帳 `T10.02.windows`）。

## 対象範囲
- **対象バイナリー**: `crates/desktop-assistant` の `soda-desktop-webview`（`--features native-webview`）。
  - 既存 Linux GTK/WebKit2GTK 実装の振る舞い・CLI 引数・境界条件を維持する。
  - Windows (`#[cfg(target_os = "windows")]`) 向けに Win32 ウィンドウ + `wry`（WebView2）実装を追加する。
- **検証スクリプト**: `scripts/smoke_windows_desktop_webview.py`（および Windows 側観測ヘルパー）を新規作成し、隔離されたローカル `soda` サーバーに対して実機 Windows 11 上で `soda-desktop-webview.exe` を起動・観測・終了検証する。本番バイナリのセキュリティ境界（`with_devtools(false)`・インプライベート・ナビゲーション/新規ウィンドウ/権限拒否）は緩和しない。
- **ドキュメント**: `docs/desktop-assistant.md` に Windows 11 WebView2 の起動・提供範囲・検証手順を追記する。
- **台帳同期**: 検証・レビュー通過後、`docs/migration/progress.json` の `T10.02.windows` を `accepted` に更新し、`docs/migration/progress.md` と親 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期する。

## 非対象範囲
- Windows 向け `soda-desktop-assistant.exe`（GTK/立ち絵・通知・会話・設定等、`T10.01.windows`）・Windows 拡張専用窓（`T7.14.windows`）・macOS（`T10.02.macos`）・Linux Wayland 追加環境（`T10.02.wayland-input`）。
- 旧 Node 版の初回移行・旧保存形式の後方互換・未接続 UI の追加。

## 受け入れ基準（AC）
- [ ] AC1: **CLI・起動境界と同一契約**: `soda-desktop-webview.exe` が `--help`（終了コード 0）、通常モード（`--url http://127.0.0.1:<port>`）、専用モード（`--url ... --workspace <UUID> --pane <UUID> --run <UUID>`）を受け付け、不正引数・非ループバック URL・不完全/非正規 UUID を終了コード 2 で拒否する。Linux・Windows 両方の単体テスト（`Launch::parse` / `permits_navigation` / `permits`）が通過する。
- [ ] AC2: **通常 WebView とナビゲーション/資格境界・IME・画像**: 隔離された `soda` に対し未認証 API が 401 を返すことを確認した上で、通常 WebView を隔離 WebView2 ユーザーデータ・インプライベート（`incognito=true`）・DevTools 無効（`with_devtools(false)`）・新規ウィンドウ/権限拒否・ループバック同一オリジン制限付きで起動し、ログイン・日本語 IME 入力→実 PTY 反映・クリップボード PNG 画像貼り付け（`POST /api/v1/panes/{id}/clipboard-image` 保存と実 PTY パス入力）・端末内画像（OSC 1337）の実描画・外部オリジン遷移のブロック（同一オリジン維持）を確認する。
- [ ] AC3: **専用エージェント端末 WebView と同じ run**: 同一サーバー上の既存 workspace/pane/run を指定して専用 WebView を起動し、`#soda-native-agent=<ws>&pane=<pane>&run=<run>` へ固定された状態で同じ run の実 PTY 出力・操作・固定 URL 以外への遷移ブロックを確認する。
- [ ] AC4: **ウィンドウ終了と PTY 継続・再起動時の資格非残存**: Win32 ウィンドウ終了（`WM_CLOSE`）で `soda-desktop-webview.exe` が終了コード 0 で終了し、サーバー側の既存 PTY セッションが継続していること、および再起動時に前回のログイン資格が引き継がれない（インプライベート境界）ことを確認する。
- [ ] AC5: **回帰・ドキュメント・台帳**: Linux 側 `sodashitsu-desktop-assistant`（`--features native-webview`）の既存ビルド・単体テストを壊さないこと、`docs/desktop-assistant.md` に Windows WebView2 の提供範囲と手順を記載すること、`migration-progress.py --check`・`./scripts/aidev smoke`・`./scripts/aidev verify --strict` が通過すること。
