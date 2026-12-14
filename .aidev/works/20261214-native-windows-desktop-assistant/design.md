# 設計書: Windows でネイティブ表示と関連操作を使う（T10.01.windows）

## 1. コアモジュール（`crates/desktop-assistant/src/windows_assistant.rs`）（AC1）
- **定数・型**:
  - `TITLE_PORTRAIT = "操舵室の立ち絵"`, `TITLE_NOTICES = "操舵室の待機通知"`, `TITLE_CONVERSATION = "操舵室の会話"`, `TITLE_SETTINGS = "操舵室の設定"`
  - `DesktopSettings { schema: u8 /* == 1 */, theme: String /* "system"|"light"|"dark" */, window_layer: String /* "normal"|"always_on_top" */, tray_enabled: bool }`（`#[serde(deny_unknown_fields)]`）。
  - 既定設定パス解決（`--config` 省略時）: Windows は `%LOCALAPPDATA%\sodashitsu\desktop.json`（未設定時は `%USERPROFILE%\.sodashitsu\desktop.json`）、非 Windows は `$XDG_CONFIG_HOME/sodashitsu/desktop.json`（未設定時は `$HOME/.config/sodashitsu/desktop.json`）。`--config` 指定時は空文字・NUL を exit `2` で拒否する。
  - `load_settings(path: &Path) -> Result<DesktopSettings, AssistantError>`: 非存在時は既定値（`schema: 1, theme: "system", window_layer: "normal", tray_enabled: false`）を返す。存在時は 8 KiB 上限・`symlink_metadata` 非 symlink 検証・`serde_json` 厳格デコード・値域検証を行い、違反時は `AssistantError::Failed`（exit `1`、元ファイル不変更）。
  - `save_settings(path: &Path, settings: &DesktopSettings) -> Result<(), AssistantError>`: 親ディレクトリ（空の場合は `"."`）が存在・非 symlink・実ディレクトリであることを検証し（既定パス使用時のみ未作成の親ディレクトリを `create_dir_all` で作成）、既存対象パスが symlink でないことを検証した上で、同一ディレクトリ内の固有一時ファイルへ書き出し `sync_all()` → `fs::rename` で原子的に置換する。
  - `settings` 実行順: 先に `load_settings(&config_path)` で既存設定を厳格検証（`schema != 1` や破損・未知フィールド時はここで即時 exit `1`・元ファイル不変）し、その後 CLI 指定の `--theme` / `--window-layer` / `--tray-enabled` をマージする。`--save` 指定時は `save_settings` 後に 1 行 JSON を出力して exit `0`、`--save` 省略時はマージ済み設定で `"操舵室の設定"` 窓を表示する。
- **引数検証・サーバー通信（`portrait` / `notices` / `conversation`）**:
  - `sodashitsu_management_client::loopback::{Loopback, validate_session}` で URL（ループバック HTTP のみ）と `SODA_SESSION` を検証し、`--workspace` / `--pane` / `--run` は `Uuid::parse_str` で検証（違反時はすべて exit `2`）。`--character` は 1..=64 文字・制御文字禁止（省略時 `"default"`、窓本文へ表示）。
  - `notices`: `Loopback::api_get(&session, "/api/v1/extension-notices")` を呼び出し、HTTP 401/403 は `AssistantError::Unauthorized`（exit `3`）、HTTP 200 は `--workspace` と通知件数・タイトルを窓表示本文へ整形。
  - `conversation`: `Loopback::api_get(&session, &format!("/api/v1/panes/{pane}/status"))` を呼び出し、HTTP 401/403 は exit `3`、返却 JSON の `run_id` が指定 `--run` と一致することを検証（不一致時は exit `1`）して `--workspace`/`--pane`/`--run` を会話窓表示本文へ整形。
- **Win32 ネイティブ窓 (`#[cfg(target_os = "windows")]`)**:
  - `RegisterClassW`（プロセス固有クラス名）＋`CreateWindowExW`（`--always-on-top` または `window_layer == "always_on_top"` 時は `WS_EX_TOPMOST`）＋`ShowWindow(SW_SHOW)`＋`UpdateWindow`。
  - `WM_PAINT`: `BeginPaint` → `DrawTextW` で日本語本文を描画 → `EndPaint`。
  - `WM_CLOSE`: `DestroyWindow`、`WM_DESTROY`: `PostQuitMessage(0)` でメッセージループを正常終了し exit `0` を返す。
  - `unsafe` は Win32 ウィンドウ登録・描画・メッセージループ部に最小限で閉じ込める。
  - 非 Windows ターゲットでは `--help`（exit `0`）および `settings --save` のみ実行可能とし、窓表示コマンドは `AssistantError::Failed("Windows native window requires Windows")`（exit `1`）を返す。

## 2. バイナリー構成（`crates/desktop-assistant/src/windows_assistant_main.rs`）（AC1）
- `crates/desktop-assistant/Cargo.toml` へ `[[bin]] name = "soda-desktop-assistant-win" path = "src/windows_assistant_main.rs"`（`required-features` なし・Linux/Windows 双方ビルド可能）を追加。
- `main()` は `sodashitsu_desktop_assistant::windows_assistant::run_cli(&args)` を呼び出す。

## 3. Windows 11 実機スモーク（`scripts/smoke_windows_desktop_assistant.py`）（AC1, AC2）
- 隔離 `soda serve`（`umask 077`, `0700`, `SODA_*` 除去）＋実 bash PTY（`run_id` 記録）と Windows 11 実機 `soda-desktop-assistant-win.exe`（PE `MZ`・SHA-256 記録）を使用:
  1. 境界確認: `--help` exit `0`、不正引数・非ループバック URL・未設定 `SODA_SESSION` exit `2`、無効 43 文字 `SODA_SESSION` での `notices` / `conversation` が exit `3`。
  2. 設定永続化と fail-closed: `settings --config <cfg> --theme dark --window-layer always_on_top --tray-enabled true --save` → schema 1 JSON 保存確認 → 再読込成功 → `schema: 2` 破損ファイルで `settings --config <bad> --save` が exit `1` で拒否され元ファイルの SHA-256 が不変であることを確認。
  3. 4 種の実 Win32 窓起動・可視観測・`WM_CLOSE` 終了:
     - `portrait --character default --always-on-top` → タイトル `"操舵室の立ち絵"`
     - `notices --url <url> --workspace <ws>`（認証済み `SODA_SESSION`）→ タイトル `"操舵室の待機通知"`
     - `conversation --url <url> --workspace <ws> --pane <pane> --run <run>`（認証済み `SODA_SESSION`）→ タイトル `"操舵室の会話"`
     - `settings --config <cfg>` → タイトル `"操舵室の設定"`
     - 各窓について PowerShell + Win32 `FindWindowW` / `IsWindowVisible` で実可視トップレベル窓を観測し、`PostMessageW(hwnd, WM_CLOSE=0x0010, 0, 0)` を送信して終了コード `0` で終了することを確認。
  4. 全終了後、隔離サーバー上の対象 PTY が同一 `run_id` で `running` 継続していることを確認。

## 4. ドキュメント・台帳（AC3）
- `docs/desktop-assistant.md` および `docs/windows-release.md` へ `soda-desktop-assistant-win.exe` の 4 窓提供範囲と非対象範囲（`T10.01.macos`・タスクトレイ常駐アイコン本体）を追記。
- `docs/migration/progress.json` の `T10.01.windows`（`1/11`）のみ `accepted` に同期し、`docs/migration/progress.md`・親台帳を更新。
