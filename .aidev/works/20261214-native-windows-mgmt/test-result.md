# 検証結果: WindowsのCLI・TUIで対応する管理操作を使う（T9.04.windows）

## 対象
- ベースコミット: `5131a9ba`
- T1 コミット: `3032dbcc`（`scripts/smoke_windows_mgmt.py`）
- Windows 11 リリースバイナリー:
  - `sodactl.exe`: PE `MZ`, SHA-256 `c323a73eddb118f118ee625c07cf11e65df03ed3e558151c91e0ffef0d54db58`
  - `soda-tui.exe`: PE `MZ`, SHA-256 `12f66144fda54b8908964423c3943cf9d40258d7829b40be1d0e5c550df264c3`

## 実行コマンドと結果

| 検証項目 | コマンド | 終了コード | 結果 |
| --- | --- | --- | --- |
| 構文チェック | `python3 -m py_compile scripts/smoke_windows_mgmt.py` | 0 | PASS |
| Windows 11 実機管理操作スモーク | `python3 scripts/smoke_windows_mgmt.py` | 0 | PASS（exit 2 境界 4 件・未認証 exit 3 9 コマンド・認証済み 8 種照会・UTF-8 `workspace organize` CRUD・`soda-tui.exe` 離脱 exit 0 / 同一 `run_id` 維持・`logout` 後 exit 3 4 コマンド） |
| 進捗台帳整合チェック | `python3 scripts/migration-progress.py --check --previous <prev_from_5131a9ba>` | 0 | PASS（`T9.04.windows` のみ増分、受入重み `60.18/67 = 89.8%`・`178/225`） |
| 標準結合スモーク | `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` | 0 | PASS（17/17） |

## 進捗台帳への影響
- `T9.04.windows`（重み `1/12`）のみ `remaining` → `accepted`。
- `T9.03.windows`・`T9.04.macos` は `remaining` を維持。
