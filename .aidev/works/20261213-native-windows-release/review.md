# レビュー結果: Windows 11 向け製品配布・導入・通常更新・障害復旧（T11.01.windows / T11.03.windows）

- 実施者: 独立最終レビュー（fresh context `ecffafbe-f6ec-453d-bbd8-bf5a47a3c48f`）
- 判定: **APPROVED**
- 指摘件数: **FINDINGS: 0**（MUST: 0 / SHOULD: 0 / NIT: 2）

## 確認項目
- AC1: `scripts/package-windows.py` による Windows 11 x86_64 MSVC 3 バイナリー（`sodactl.exe` / `soda-desktop-webview.exe` / `soda-desktop-screenshot.exe`）＋`INSTALL.md`＋`manifest.json` 梱包、全 `.exe` の PE `MZ` 検査、既存アーカイブ上書き拒否および `os.link` 原子的配置を確認。
- AC2: `scripts/smoke_windows_release.py` による v1/v2 2 版アーカイブ検証、v1 新規導入と 3 バイナリー実機動作、v1→v2 通常更新（セッション・ワークスペース UUID・実 PTY 継続）、改ざんアーカイブの切替前 SHA-256 拒否と既存バイナリー・サーバー状態 SHA-256 不変、`logout` 失効（exit 3）を確認。
- AC3: `docs/windows-release.md` に構成・機能別提供水準（非対象境界含む）・導入/更新/復旧/削除・実機検証手順を明記。
- AC4: `crates/` および `scripts/package-windows-cli.py` 無変更、`docs/migration/progress.json` は `T11.01.windows` と `T11.03.windows` のみ `accepted` 化、親台帳・`progress.md` 同期、標準スモーク 17 本および `aidev verify --strict` 通過。

## NIT（非ブロッキング）
1. `scripts/smoke_windows_release.py` の `verify_and_extract` で `manifest.json` の `rel` パスに対するパストラバーサル防御があるとさらに堅牢。
2. `stage_v2.rename(current_dir)` 後に `current_dir / "manifest.json"` を明示的に再読込して `sourceCommit` を照合するとより明示的。
