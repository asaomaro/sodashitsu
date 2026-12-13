# 要件定義: Windows 11 向け製品配布・導入・通常更新・障害復旧（T11.01.windows / T11.03.windows）

## 目的
Windows 11（`x86_64-pc-windows-msvc`）向けの統合配布アーカイブ（`sodactl.exe`・`soda-desktop-webview.exe`・`soda-desktop-screenshot.exe`・`INSTALL.md`・`manifest.json`）を生成するパッケージャー、配布ドキュメント、および実機検証スモークを整備し、新規導入・対象機能利用・通常更新（v1→v2）・破損更新の拒否と既存導入/状態保全（復旧）を Windows 11 実機で確認して、親台帳 `T11.01.windows` および `T11.03.windows` を受け入れる。

## 対象範囲
- **配布パッケージャー（`scripts/package-windows.py`）**:
  - `sodashitsu-windows-x86_64-<commit12>.zip` を生成し、`bin/sodactl.exe`・`bin/soda-desktop-webview.exe`・`bin/soda-desktop-screenshot.exe`・`INSTALL.md`（`docs/windows-release.md` 由来）・`manifest.json`（`sourceCommit`・`target`・`profile`・`rustc`・`bundle: "windows"`・全ファイルの `bytes` / `sha256`）を同梱する。
  - `--prebuilt-dir <dir>` で既存の Windows MSVC リリースバイナリーを再利用でき、全 `.exe` の PE `MZ` ヘッダーを検証する。既存アーカイブの上書きを拒否し、原子的配置（`os.link`）で公開する。
- **配布ドキュメント（`docs/windows-release.md`）**:
  - Windows 11 配布アーカイブの構成、機能別提供水準（対象: `sodactl.exe` CLI/認証/管理、`soda-desktop-webview.exe` 通常/専用/拡張 WebView2、`soda-desktop-screenshot.exe` ネイティブ Win32 画面取得、および非対象境界: サーバー本体 `soda serve` は Linux/WSL2 側、Windows ネイティブ TUI・GTK 代替 UI・Windows VOICEVOX 再生・macOS 等は別範囲）、新規導入・通常更新・失敗時復旧/ロールバック・アンインストール手順を明記する。
- **Windows 11 実機配布スモーク（`scripts/smoke_windows_release.py`）**:
  - 異なる 2 リビジョン（`HEAD~1` = v1、`HEAD` = v2）の配布 zip を生成・展開し、以下を Windows 11 実機上で検証する:
    1. **アーカイブ整合**: `manifest.json` の全ファイル SHA-256・サイズ、PE `MZ` ヘッダー、既存アーカイブ上書き拒否。
    2. **新規導入と対象機能利用（v1、`T11.01.windows` + `T11.03.windows` 導入）**: 隔離 `soda serve`（umask 077, `0700`, `SODA_*` 除去）に対し、展開済み v1 の `sodactl.exe`（未認証 exit 3・login・state・workspace create＋実 PTY）・`soda-desktop-webview.exe`（実ウィンドウ `"操舵室 WebView"` 起動＆`WM_CLOSE` exit 0・PTY 継続）・`soda-desktop-screenshot.exe`（実ウィンドウ `"画面取得"`・`WDA_EXCLUDEFROMCAPTURE`・取得＆PNG 保存・`WM_CLOSE` exit 0）がすべて動作すること。
    3. **通常更新（v1 → v2、`T11.03.windows` 更新）**: 導入先 `current/` を v1 から v2 へ更新（v2 展開＆`manifest.json` 検証後に切替）し、`current/manifest.json` が v2 を指すこと、および既存セッション・ワークスペース UUID・実 PTY が保持されたまま v2 の `sodactl.exe`・`soda-desktop-webview.exe`・`soda-desktop-screenshot.exe` が正常動作すること。
    4. **障害時の拒否と復旧（`T11.03.windows` 復旧）**: `bin/sodactl.exe` を 1 バイト改ざんした破損アーカイブからの更新試行が `manifest.json` SHA-256 検証で切替前に拒否され、既存 `current/` の全バイナリー SHA-256 および隔離 `soda` 状態ファイル SHA-256 が完全に不変であること、その後も既存 `current/bin/sodactl.exe` で認証・ワークスペース照会・`logout` 失効（exit 3）が正常に完了すること。
- **台帳同期**:
  - `docs/migration/progress.json` の `T11.01.windows` と `T11.03.windows` のみを `accepted` に更新し、`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期する。

## 非対象範囲
- `T11.01.linux-core`・`T11.01.linux-full`・`T11.01.macos`、`T11.02.*`、`T11.03.linux-native`・`T11.03.macos`、`T9.02.windows`・`T9.03.windows`・`T9.04.windows`・`T10.01.windows`・`T10.04.windows`。
- 製品 Rust ソースコードの不要な変更、旧 Node 版互換や初回移行処理の追加。

## 受け入れ基準（AC）
- [ ] AC1: `scripts/package-windows.py` が Windows MSVC バイナリー 3 本＋`INSTALL.md`＋`manifest.json` を含む `sodashitsu-windows-x86_64-<commit12>.zip` を生成し、PE `MZ` 検査と既存アーカイブ上書き拒否を行うこと。
- [ ] AC2: Windows 11 実機上で `scripts/smoke_windows_release.py` が PASS し、v1/v2 2 版アーカイブの `manifest.json` SHA-256 検証、v1 新規導入と 3 バイナリー（`sodactl.exe` / `soda-desktop-webview.exe` / `soda-desktop-screenshot.exe`）の実機動作、v1→v2 通常更新（セッション・ワークスペース UUID・実 PTY 保持）、および破損更新アーカイブの切替前拒否＋既存導入/状態 SHA-256 保全＋継続利用・`logout` 失効を確認すること。
- [ ] AC3: `docs/windows-release.md` に Windows 11 配布アーカイブ構成・機能別提供水準（非対象境界含む）・導入/更新/復旧/削除手順を明記すること。
- [ ] AC4: `docs/migration/progress.json`（`T11.01.windows` と `T11.03.windows` のみ `accepted`）・`docs/migration/progress.md`・親台帳を同期し、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、`./scripts/aidev verify --strict` が通過すること。
