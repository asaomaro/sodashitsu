# 設計書: Windows 11 向け製品配布・導入・通常更新・障害復旧（T11.01.windows / T11.03.windows）

## 1. `docs/windows-release.md`
- 構成:
  - 配布アーカイブ形式（`sodashitsu-windows-x86_64-<commit12>.zip`）と同梱物一覧（`bin/sodactl.exe`・`bin/soda-desktop-webview.exe`・`bin/soda-desktop-screenshot.exe`・`INSTALL.md`・`manifest.json`）。
  - 機能別提供水準表（対象: CLI/認証/管理、通常/専用/拡張 WebView2、Win32 ネイティブ画面取得；非対象/別範囲: サーバー本体 `soda serve`、Windows ネイティブ TUI、Windows ネイティブ GTK 代替 UI、Windows VOICEVOX 音声再生、macOS）。
  - 新規導入（展開・`manifest.json` SHA-256 検証・動作確認）、通常更新（ステージ展開→SHA-256 検証→バックアップ退避→切替→動作確認）、障害復旧・ロールバック（検証失敗時の切替中止・既存導入/サーバー状態保全・旧版戻し）、アンインストール手順。

## 2. `scripts/package-windows.py`
- 既存の `scripts/package-windows-cli.py`（`T9.01.windows` 用・変更しない）のパターンを踏襲し、Windows 統合配布アーカイブを生成:
  - 引数: `output_directory`, `--revision`（既定 `HEAD`）, `--prebuilt-dir`（3 本の `.exe` が置かれたディレクトリ）, `--rustc`（省略時は Windows `rustc.exe -vV` を動的検出）, `--instructions`（省略時は `docs/windows-release.md` を読む。未コミット時フォールバックとして `--instructions-from-working-tree` も許容しつつ既定は `git show HEAD:docs/windows-release.md` またはファイル直読）。
  - 同梱対象: `bin/sodactl.exe`, `bin/soda-desktop-webview.exe`, `bin/soda-desktop-screenshot.exe`, `INSTALL.md`, `manifest.json`。
  - 各 `.exe` の先頭 2 バイトが `b"MZ"` であることを検証。
  - `manifest.json` に `sourceCommit`, `target: "x86_64-pc-windows-msvc"`, `profile: "release"`, `bundle: "windows"`, `rustc`, `files: { <rel>: { bytes, sha256 } }` を記録。
  - `output.exists()` の場合は `FileExistsError` で拒否し、一時ファイル作成後に `os.link(stage, output)` で原子的に公開。

## 3. `scripts/smoke_windows_release.py`
- 既存の `scripts/smoke_windows_cli.py`, `scripts/smoke_windows_desktop_webview.py`, `scripts/smoke_windows_screenshot.py` のヘルパーを再利用し、ローカルユーザー名や固定パスをハードコードせず `%TEMP%` + `wslpath` で動的解決する。
- 実行ステップ:
  1. `scripts/package-windows.py` で `HEAD~1`（v1）と `HEAD`（v2）の 2 版 zip を生成し、同パス再実行で既存上書き拒否（非 0）を確認。
  2. 検証付き展開関数 `verify_and_extract(zip_path, dest_dir)` を実装（zip 内の `manifest.json` を読み込み、全ファイルの存在・`bytes`・`sha256` と `.exe` の PE `MZ` を検証してから `dest_dir` へ展開）。
  3. **v1 新規導入＆実機利用**: `current/` へ v1 を配置し、隔離 `soda serve`（umask 077, `0700`, `SODA_*` 除去）を起動。
     - `current/bin/sodactl.exe`: 未認証 `session` exit `3` → `login` → `session` (`authenticated: true`) → `state` → `workspace create`（`workspace_id`, `pane_id` 取得）。
     - `current/bin/soda-desktop-webview.exe`: `--help` exit `0` → `--url <url>` で実ウィンドウ `"操舵室 WebView"` 起動 → `WM_CLOSE` exit `0` → サーバー側 PTY `run_id` 継続確認。
     - `current/bin/soda-desktop-screenshot.exe`: `--help` exit `0` → `smoke_windows_screenshot.py` の `run_ps_case(..., "capture-save", ...)` で `"画面取得"`・`affinity == 0x11`・取得＆PNG 保存・`WM_CLOSE` exit `0`・`IHDR` 検証。
  4. **v1 → v2 通常更新**: `v2` を別ステージディレクトリへ `verify_and_extract` → 成功確認後に `current` → `backup-v1`、`stage-v2` → `current` へ切替。
     - `current/manifest.json` の `sourceCommit` が v2 一致。
     - 同一セッション＆同一隔離 `soda`（さらに `soda` 再起動も確認せずとも既存 `workspace_id` / `run_id` 保持）に対して `current/bin/sodactl.exe state` で既存 `workspace_id` 保持を確認。
     - `current/bin/soda-desktop-webview.exe` 起動→`WM_CLOSE` exit `0`（PTY 継続）および `current/bin/soda-desktop-screenshot.exe` 取得→保存→`WM_CLOSE` exit `0` を確認。
  5. **破損更新の拒否と復旧**: v2 zip をコピーして `bin/sodactl.exe` の 1 バイトを改ざんした破損 zip を作成。更新処理（`verify_and_extract`）が SHA-256 不一致で切替前に拒否することを確認し、`current/bin/*.exe` 全 3 本の SHA-256 および隔離 `soda` 状態ファイル群の SHA-256 が完全に不変であることを確認。その後 `current/bin/sodactl.exe state`（既存 `workspace_id` 継続）と `logout` → 失効後 `session` exit `3` を確認。
  6. `finally` で `soda`・残存プロセス・Windows/Linux 一時ディレクトリを確実に回収。

## 4. 台帳同期
- `docs/migration/progress.json` の `T11.01.windows` と `T11.03.windows` のみを `accepted` に更新し、`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期。
