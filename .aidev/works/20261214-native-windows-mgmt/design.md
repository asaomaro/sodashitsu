# 設計書: WindowsのCLI・TUIで対応する管理操作を使う（T9.04.windows）

## 1. 既存 Windows ネイティブ成果物の利用と検証範囲
- `crates/sodactl/src/main.rs` は Linux 専用コマンド（`work mcp`, `pane --current`, ローカルホスト専用の `work file|skill|git|exec`, `preview`, `ask`, `display`, `plugin` 等）を除くリモート HTTP 管理コマンド（`login`, `session`, `state`, `logout`, `workspace`, `workspace organize`, `ext list`, `machine list`, `agent list`, `agent integrations`, `graph show` 等）をすでに `x86_64-pc-windows-msvc` でビルド可能としている。
- `crates/tui/src/bin/soda_tui.rs` は `T9.02.windows` で受入済みの Windows 11 ネイティブ TUI（`soda-tui.exe`）であり、`sodactl.exe` で作成したペインへの接続・描画・`Ctrl+B q` 離脱・同一 `run_id` 維持の連携確認に使用する。
- Windows MSVC で `sodactl.exe` を最新 HEAD 相当でビルド（`--release --locked`、必要時のみ再ビルド）し、PE `MZ` ヘッダーと SHA-256 を検証記録へ残す。

## 2. Windows 11 実機管理操作スモーク（`scripts/smoke_windows_mgmt.py`）
既存の `scripts/smoke_windows_cli.py`（`start_soda`, `stop_soda`, `run_win_sodactl`, `assert_single_line_json`）および `scripts/smoke_windows_desktop_webview.py`（`run_cmd_echo`, `sha256_file`, `wslpath`）を再利用し、隔離 `soda serve`（`umask 077`, `0700`, `SODA_*` 除去）に対して以下を実機検証する:

1. **バイナリー識別**:
   - `sodactl.exe` と `soda-tui.exe` の PE `MZ` ヘッダーおよび SHA-256 を検証・出力。
2. **権限分離・入力境界（AC1）**:
   - 不明サブコマンド → exit `2`（空 stdout・1 行 JSON stderr）
   - `SODA_SESSION` 未設定での `state --url <url>` / `workspace list --url <url>` → exit `2`（空 stdout・1 行 JSON stderr）
   - 非ループバック HTTP（`state --url http://example.invalid:3000`）→ exit `2`
   - 無効 43 文字 `SODA_SESSION` での 9 種の管理コマンド（`state`, `workspace list`, `workspace organize list`, `workspace organize group-create --label x`, `ext list`, `machine list`, `agent list`, `agent integrations --json`, `graph show --json`）→ すべて exit `3`（空 stdout・1 行 JSON stderr）
3. **認証済み管理操作・UTF-8 整理・TUI 連携（AC2）**:
   - `sodactl.exe login` → 43 文字セッション取得（exit `0`）
   - 8 種の読み取り系管理コマンド（`state`, `workspace list`, `workspace organize list`, `ext list`, `machine list`, `agent list`, `agent integrations --json`, `graph show --json`）→ すべて exit `0`・1 行 JSON
   - `workspace create --cwd <work_dir> --shell /bin/bash` → `workspace_id`, `pane_id` 取得
   - `graph show --json` および `GET /api/v1/panes/<pane_id>/status` → 作成済みペインと稼働中 `run_id` を確認
   - `workspace organize`:
     - `group-create --label "Windows管理グループ"` → `target_id`（`group_id`）
     - `group-rename --group <group_id> --label "Windows本番管理"`
     - `set-membership --workspace <workspace_id> --expect-group none --group <group_id>`
     - `collapse-group --group <group_id>` → `expand-group --group <group_id>`
     - `list` で改名後ラベル・メンバー所属を検証
     - `group-delete --group <group_id> --confirm <group_id> --expect-label "Windows本番管理" --expect-members <workspace_id>` で削除完了を検証
   - `soda-tui.exe --url <url> --pane <pane_id> --cols 120 --rows 36` を起動し、初期端末描画を観測後に `Ctrl+B q`（`b"\x02q"`）で正常離脱（exit `0`）し、`sodactl.exe graph show --json` および `GET /api/v1/panes/<pane_id>/status` で同一 `run_id` の継続を確認
4. **終了とセッション失効（AC3）**:
   - `sodactl.exe logout --url <url>` → exit `0`・1 行 JSON
   - 失効後、同一 `SODA_SESSION` で `session`, `workspace list`, `ext list`, `machine list` がすべて exit `3` で拒否されることを確認

## 3. ドキュメント・台帳同期（AC4）
- `docs/windows-release.md` に Windows 11 CLI・TUI 管理操作の提供範囲（8 種照会・ワークスペース／グループ整理・`graph show --json` ペイン状態・TUI 連携・権限分離・セッション失効）と非対象範囲（`T9.03.windows`・`T9.04.macos`・Linux 専用コマンド群）を追記。
- `docs/migration/progress.json` の `T9.04.windows`（重み `1/12`）のみ `accepted` へ更新（既存 `"note"` は維持し `"progressNote"` を追記）し、`docs/migration/progress.md` と親台帳を更新。
