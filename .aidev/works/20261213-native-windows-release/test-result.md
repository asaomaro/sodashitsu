# 検証結果: Windows 11 向け製品配布・導入・通常更新・障害復旧（T11.01.windows / T11.03.windows）

## 対象
- ブランチ: `feature/native-windows-release`（ベース `main` @ `c2348ccc`）
- T1 コミット: `91c35e50`（製品 Rust ソース変更なし）

## 1. Windows 11 実機配布・導入・通常更新・復旧スモーク（AC1, AC2, AC3）
- コマンド: `python3 -m py_compile scripts/package-windows.py scripts/smoke_windows_release.py && python3 scripts/smoke_windows_release.py`
- 終了コード: `0`（`status: "PASS"`）
- 確認内容:
  - **2 版アーカイブ生成・上書き拒否（AC1）**: `v1`（`f93932757f27`）・`v2`（`c2348cccf66f`）の 2 つの `sodashitsu-windows-x86_64-<commit12>.zip` を生成し、同パス再生成が非 0 で拒否されることを確認。全ファイルの `manifest.json` SHA-256・サイズ・PE `MZ` 検証を通過。
  - **v1 新規導入・対象機能利用（AC2 / T11.01.windows）**: 隔離 `soda serve`（umask 077, `0700`）に対し、展開済み v1 の `sodactl.exe`（未認証 exit 3・login・session・workspace create `32707fac-...` / PTY `e54ae472-...`）、`soda-desktop-webview.exe`（`"操舵室 WebView"` 起動・`WM_CLOSE` exit 0・PTY 継続）、`soda-desktop-screenshot.exe`（`"画面取得"`・`WDA_EXCLUDEFROMCAPTURE=0x11`・1 回限定取得・有効 PNG `3200x2000 / 1,205,828 bytes`・`WM_CLOSE` exit 0）を確認。
  - **v1 → v2 通常更新（AC2 / T11.03.windows）**: ステージ検証・バックアップ退避・切替後、`current/manifest.json` が v2 を指し、既存セッション・ワークスペース UUID・実 PTY `run_id` を保持したまま v2 の 3 バイナリー（`sodactl.exe` / `soda-desktop-webview.exe` exit 0 / `soda-desktop-screenshot.exe` `3200x2000 / 1,206,016 bytes` exit 0）が正常動作することを確認。
  - **破損更新拒否と復旧（AC2 / T11.03.windows）**: `bin/sodactl.exe` 1 バイト改ざんアーカイブが切替前に `SHA-256 mismatch` で拒否され、`current/bin/*.exe` 全 3 本および隔離 `soda` 状態ファイル群の SHA-256 が完全に不変であること、その後も既存 `sodactl.exe` でワークスペース照会・`logout` 失効（失効後 `session` exit 3）が動作することを確認。

## 2. 標準スモーク・台帳整合・厳格検証（AC4）
- `python3 scripts/migration-progress.py --check --previous <prev>`: exit `0`（`OK: 受入重み 59.87/67 (89.4%）、完全受入 47/67 (70.1%)。段階: 受入済み 175/225 件`、`59.58/67 (88.9%) → 59.87/67 (89.4%)`、`T11.01.windows` と `T11.03.windows` のみ追加受入）
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`: exit `0`（`smoke: pass (exit 0, 17 本)`、4m13s）
- `./scripts/aidev verify --strict`: 独立最終レビュー（`FINDINGS: 0`）通過後に確認済み（exit `0`）
