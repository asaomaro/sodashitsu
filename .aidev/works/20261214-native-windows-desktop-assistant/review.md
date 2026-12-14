# レビュー記録: Windows でネイティブ表示と関連操作を使う（T10.01.windows）

## 独立最終レビュー（R1）
- **対象**: `feature/native-windows-desktop-assistant` vs `main` (`9607a92e`)＋T3 更新一式
- **確認項目**:
  - Win32 ウィンドウライフサイクル（`RegisterClassW` / `CreateWindowExW` / `WS_EX_TOPMOST` / `WM_PAINT` `DrawTextW` / `WM_CLOSE` `DestroyWindow` / `WM_DESTROY` `PostQuitMessage(0)`）および非 Windows での fail-closed 拒否
  - schema 1 設定（`#[serde(deny_unknown_fields)]`、8 KiB 上限、symlink 拒否、`load_settings` 先行検証による未知 schema 2 fail-closed 保護、固有一時ファイル `create_new`＋`sync_all`＋`fs::rename` 原子的保存）
  - 4 サブコマンド引数検証（`Loopback::parse`, `Uuid::parse_str`, `validate_session`）、HTTP 401/403 → exit `3`、`conversation` の `run_id` 一致検証、終了コード 0/1/2/3
  - Windows 11 実機 `soda-desktop-assistant-win.exe`（PE `MZ`, SHA-256 `c920ead84de295c2520d412e16e5a4fbef55c9e1ee2ed828266df0a62b36ea70`）での 4 種実 Win32 トップレベル窓の可視観測・`WM_CLOSE` exit `0`・設定永続化＆schema 2 fail-closed・認証境界・PTY 同一 `run_id` 継続
  - 標準 `aidev smoke`（17/17 PASS）・台帳同期（`T10.01.windows` のみ受入、既存 `"note"` 保持）・ドキュメント（`T10.01.macos`・タスクトレイ常駐アイコン本体の非対象明記）・レガシー互換非混入
- **指摘**:
  - MUST: 0
  - SHOULD: 0

FINDINGS: 0
