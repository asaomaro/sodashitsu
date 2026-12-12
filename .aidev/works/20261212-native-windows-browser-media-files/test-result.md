# 検証結果: 20261212-native-windows-browser-media-files（T13.01.windows）

## 対象・固定バイナリー
- 対象 HEAD（作業開始ベース）: `79450c47`（`main`、製品コード変更なし）
- 実行環境: 実機 Windows 11 ホスト（`C:\Program Files\nodejs\node.exe` `win32 x64 v24.19.0`、`C:\Program Files\Google\Chrome\Application\chrome.exe`、`C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe`）＋WSL2 隔離 `soda`
- 固定 release バイナリー SHA-256:
  - `target/release/soda`: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`

## 実行記録

### 1. Windows 11 実機 Chrome / Edge E2E（AC1 / T1）
- コマンド: `node scripts/smoke_windows_browser_media_files.mjs`
- 結果: **exit 0（10s）**
- 観測出力:
  - `PASS: Windows 11 Chrome & Edge media/files/clipboard E2E (unauth=401x2, chrome[Win32]: osc1337=840px kitty=840px sixel=288px dropSingle=ok dropMulti=ordered clipPng=ok, edge[Win32]: osc1337=840px, pageErrors=0, legacy=0)`

### 2. ドキュメント・台帳・標準スモーク（AC2 / AC3 / AC4）
- `docs/web.md`: Windows 11 実機ブラウザー（Chrome / Edge）での画像表示（OSC 1337 / Kitty / Sixel）・単一/複数ファイルドロップ・クリップボード PNG 貼り付けの提供範囲および除外・非対応境界を追記。
- `python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-t1301-win.json`: **exit 0**（`OK: 受入重み 58.58/67 (87.4%）、完全受入 47/67 (70.1%)。行内訳: 完全 47、部分 19、未受入 1。段階: 受入済み 166/225 件`）。
- `./scripts/aidev smoke`: **exit 0（17/17 本 PASS）**。
- 独立 `cross` レビュー: Round 1 `FINDINGS: 1`（`design.md` §2.2 の `--enable-unsafe-swiftshader` 同期）→ 修正後 Round 2 `FINDINGS: 0`。
