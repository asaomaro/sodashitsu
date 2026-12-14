# タスク計画: WindowsのCLI・TUIで対応する管理操作を使う（T9.04.windows）

## タスク
- [x] T1: Windows 11 実機 CLI・TUI 管理操作・権限分離・終了スモークの実装と実行
      AC: AC1, AC2, AC3
      対象: `scripts/smoke_windows_mgmt.py`
      検証: Windows MSVC の `sodactl.exe` / `soda-tui.exe`（PE `MZ`・SHA-256 記録）を用いて `python3 -m py_compile scripts/smoke_windows_mgmt.py && python3 scripts/smoke_windows_mgmt.py` を実行し、権限分離（exit 2 / exit 3）・8 種管理照会・UTF-8 ワークスペース整理 CRUD・`graph show --json` および `/api/v1/panes/<pane_id>/status` による `run_id` 検証・`soda-tui.exe` 連携離脱・`logout` 後失効（exit 3）を確認する。
- [x] T2: ドキュメント更新・進捗台帳同期・標準スモーク・独立最終レビュー・マージ
      AC: AC4
      対象: `docs/windows-release.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261214-native-windows-mgmt/{decisions,test-result,review}.md`
      検証: `docs/windows-release.md` 追記、`T9.04.windows` のみ `accepted` 同期、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_windows_mgmt.py` | Windows 11 実機 `sodactl.exe` / `soda-tui.exe` の管理操作・権限分離・TUI 連携・終了失効 | `python3 scripts/smoke_windows_mgmt.py` |
| `docs/windows-release.md`・`docs/migration/progress.{json,md}`・親台帳 | Windows 管理操作仕様・進捗集計・標準スモーク整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、`./scripts/aidev verify --strict` |
