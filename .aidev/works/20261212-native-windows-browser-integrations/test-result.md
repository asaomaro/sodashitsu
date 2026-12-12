# 検証結果: 20261212-native-windows-browser-integrations（T13.04.windows）

## 対象・固定バイナリー
- 対象 HEAD（作業開始ベース）: `de7c966d`（`main`、製品コード変更なし）
- 実行環境: 実機 Windows 11 ホスト（`C:\Program Files\nodejs\node.exe` `win32 x64 v24.19.0`、`C:\Program Files\Google\Chrome\Application\chrome.exe`、`C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe`）＋WSL2 隔離 `soda`・`sodactl`
- 固定 release バイナリー SHA-256:
  - `target/release/soda`: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`
  - `target/release/sodactl`: `26c8b12567d06b0700578feb0f4bc7231354ddb7878a60aab79283685b427d03`

## 実行記録

### 1. Windows 11 実機 Chrome / Edge 画面連携 E2E（AC1 / T1）
- コマンド: `node scripts/smoke_windows_browser_integrations.mjs`
- 結果: **exit 0**
- 観測出力:
  - `PASS: Windows 11 Chrome & Edge integrations E2E (unauth=401, chrome[Win32]: ime="日本語連携確認" aria+Escape->BUTTON.sidebar-btn sidebar-footer-menu+kbdPty=ok sodactl-ask=answered sodactl-display=set+close, edge[Win32]: ime="エッジ日本語", pageErrors=0, legacy=0)`

### 2. ドキュメント・台帳・標準スモーク（AC2 / AC3 / AC4）
- `docs/web.md`: Windows 11 実機ブラウザー（Chrome / Edge）での IME 確定入力・支援機能（ARIA・キーボード `Escape` フォーカス復帰）・既存 CLI（`sodactl ask` / `display set`・`close`）画面連携の提供範囲および除外・非対応境界を追記。
- `python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-t1304-win.json`: **exit 0**（`OK: 受入重み 58.69/67 (87.6%）、完全受入 47/67 (70.1%)。行内訳: 完全 47、部分 19、未受入 1。段階: 受入済み 167/225 件`）。
- `./scripts/aidev smoke`: **exit 0（17/17 本 PASS）**。
- 独立 `cross` レビュー: **FINDINGS: 0**（契約・入口・文書・台帳すべて整合）。
