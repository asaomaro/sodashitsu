# 判断記録: Windows でネイティブ表示と関連操作を使う（T10.01.windows）

- **純 Win32 ネイティブ窓構成**: GTK3 に依存しない `soda-desktop-assistant-win.exe` を `crates/desktop-assistant` に追加し、既存の `windows-sys = "=0.61.2"` のみで `RegisterClassW` / `CreateWindowExW` / `DrawTextW` / `WM_CLOSE` を実装した。
- **設定 schema 1 の厳格 fail-closed**: `settings` 実行時は必ず `load_settings` で既存ファイルを検証してから CLI 指定値をマージする順序とし、未知 schema（`schema: 2`）や未知フィールド・シンボリックリンク・8 KiB 超過時は exit `1` で元ファイルを不変のまま拒否する。
- **認証・run_id 照合境界**: `notices` / `conversation` は `Loopback::parse` と `validate_session` でループバック URL と `SODA_SESSION` 形式を事前検証（exit `2`）、HTTP 401/403 は exit `3`、`conversation` ではサーバー返却 `run_id` の一致も必須とした。
- **非対象範囲**: `T10.01.macos` および Windows タスクトレイ常駐アイコン本体は別範囲として文書化した。
