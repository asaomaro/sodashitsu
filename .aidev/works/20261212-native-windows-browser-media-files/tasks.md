# タスク分解: Windows 実機ブラウザー（Chrome / Edge）での画像表示・ファイル受け渡し・クリップボードの正式受入（T13.01.windows）

## タスク
- [x] T1: `scripts/smoke_windows_browser_media_files.mjs` および `scripts/win_cdp_media_driver.mjs` の実装と Windows 実機 Chrome / Edge E2E 実行
      AC: AC1
      検証: `node scripts/smoke_windows_browser_media_files.mjs` を実行し、実機 Windows 11 ホストの `node.exe`（`win32`）・`chrome.exe`・`msedge.exe`（`navigator.platform === "Win32"`）上で、未認証 `401`（`clipboard-image`/`dropped-file`）、Windows Chrome での採用済み Vue ログイン・インライン画像 3 方式（OSC 1337 / Kitty `f=100` / Sixel）実画素描画・単一/複数ファイルドロップ（`state/dropped-files/` 保存＆実 PTY 順序付き引用パス）・クリップボード PNG 貼り付け（`state/clipboard-images/` 保存＆実 PTY 到達）、Windows Edge（`Edg/`）でのログイン・OSC 1337 実画素描画・実 PTY 継続、および双方での `pageErrors === 0`・レガシー参照 `0` を確認する（条件待機のみ）。
- [x] T2: `docs/web.md` への Windows 実機ブラウザー（Chrome / Edge）提供範囲および非対応／除外境界の追記
      AC: AC2
      検証: `docs/web.md` に Windows 実機ブラウザー（Chrome / Edge）での画像・ファイル・クリップボード提供範囲、および非対応／除外境界（Windows ネイティブ `.exe` 版 `soda` / WebView2 / Windows ネイティブ TUI は別段階、`T13.04.windows` は別段階）を追記する。
- [x] T3: 標準スモーク（17/17 本）による退行確認
      AC: AC3
      検証: `./scripts/aidev smoke` を実行し 17/17 本全通過を確認する。
- [x] T4: 進捗台帳・親台帳同期、証跡記録、独立レビューおよび着地（ローカルコミット・push・`main` マージ＆push）
      AC: AC4
      検証: `docs/migration/progress.json`（`T13.01.windows` のみ `accepted`、`note`・重み・残余 `T13.01.macos` は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させた上で、`decisions.md`・`test-result.md` を記録し、独立 cross レビュー・fresh final レビュー通過後に着地する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_windows_browser_media_files.mjs`・`scripts/win_cdp_media_driver.mjs` | Windows 実機 Chrome/Edge での画像 3 方式・ファイルドロップ・クリップボード PNG・PTY 継続 | `node scripts/smoke_windows_browser_media_files.mjs` |
| `docs/web.md`・`docs/migration/progress.{json,md}`・親台帳 | Windows ブラウザー提供範囲仕様・進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`./scripts/aidev smoke` |
