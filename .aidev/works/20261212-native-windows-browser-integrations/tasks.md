# タスク分解: Windows 実機ブラウザー（Chrome / Edge）での IME・支援機能・既存 CLI 画面連携の正式受入（T13.04.windows）

## タスク
- [x] T1: `scripts/smoke_windows_browser_integrations.mjs` および `scripts/win_cdp_integrations_driver.mjs` の実装と Windows 実機 Chrome / Edge E2E 実行
      AC: AC1
      検証: `node scripts/smoke_windows_browser_integrations.mjs` を実行し、実機 Windows 11 ホストの `node.exe`（`win32`）・`chrome.exe`・`msedge.exe`（`navigator.platform === "Win32"`）上で、未認証 `401`（`POST /api/v1/workspaces`）、Windows Chrome での IME 日本語確定（`"日本語連携確認"`）実 PTY 到達・ARIA 要素＆キーボード `Escape` フォーカス復帰＋ブラウザー側キーボード入力での実 PTY マーカー生成・`sodactl ask` 質問表示（`<ask-form>` `shadowRoot` `h1[data-ask-title]`）→回答→exit `0` JSON 一致・`sodactl display set`/`close` 表示＆非表示、Windows Edge（`Edg/`）でのログイン・IME 日本語確定（`"エッジ日本語"`）実 PTY 到達、および双方での `pageErrors === 0`・レガシー参照 `0`・実 PTY 継続を確認する（条件待機のみ）。
- [x] T2: `docs/web.md` への Windows 実機ブラウザー（Chrome / Edge）IME・支援機能・`sodactl` 画面連携提供範囲および除外・非対応境界の追記
      AC: AC2
      検証: `docs/web.md` に Windows 実機ブラウザー（Chrome / Edge）での IME 確定入力（DOM Composition）・支援機能（ARIA・キーボード `Escape` フォーカス復帰）・既存 CLI（`sodactl ask` / `display set`・`close`）画面連携の提供範囲、および除外・非対応境界を追記する。
- [x] T3: 標準スモーク（17/17 本）による退行確認
      AC: AC3
      検証: `./scripts/aidev smoke` を実行し 17/17 本全通過を確認する。
- [x] T4: 進捗台帳・親台帳同期、証跡記録、独立レビューおよび着地（ローカルコミット・push・`main` マージ＆push）
      AC: AC4
      検証: `docs/migration/progress.json`（`T13.04.windows` のみ `accepted`、`note`・重み・残余 `T13.04.macos` は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させた上で、`decisions.md`・`test-result.md` を記録し、独立 cross レビュー・fresh final レビュー通過後に着地する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_windows_browser_integrations.mjs`・`scripts/win_cdp_integrations_driver.mjs` | Windows 実機 Chrome/Edge での IME・ARIA/Escape フォーカス復帰・`sodactl ask`/`display`・PTY 継続 | `node scripts/smoke_windows_browser_integrations.mjs` |
| `docs/web.md`・`docs/migration/progress.{json,md}`・親台帳 | Windows ブラウザー画面連携提供範囲仕様・進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`./scripts/aidev smoke` |
