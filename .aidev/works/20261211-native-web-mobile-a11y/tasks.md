# タスク分解: Web モバイル画面操作・キーボード／支援機能操作の正式受入（T13.04.mobile-features / T13.04.accessibility）

## タスク
- [x] T1: Web キーボード・フォーカス・クリップボードキー Vitest 単体試験 3 ファイルの再確認
      AC: AC1
      検証: `pnpm --dir web exec vitest run tests/keyboard.test.ts tests/clipboard-key.test.ts tests/display-focus.test.ts` の全通過を確認し `test-result.md` へ記録する。
- [x] T2: 実 Chromium E2E スモーク `scripts/smoke_web_mobile_and_a11y.mjs` 作成・実行と `.aidev/config.yml` 登録
      AC: AC2, AC3, AC4
      検証: 隔離 `0700` 環境で固定 release `soda` と実 Chromium を起動し、(1) デスクトップコンテキストでのワークスペース作成・ARIA ロール／ラベル・キーボード連続操作（メニュー→設定→`Space` スイッチ切替→`Escape` 閉鎖後のマウスクリックなしフォーカス復帰＆`Tab` 端末復帰・実 PTY 入力）、(2) モバイルコンテキスト（`390x844`/`hasTouch`/`isMobile`）での `.mobile-shell`・`PanePicker`・ダッシュボード遷移＆復帰・`ExtraKeys` 開閉・連携グラフダイアログ開閉・設定ダイアログ開閉・実 PTY 入力、`pageerror=0`・`legacyRequests=0` を確認し、`.aidev/config.yml` へ登録して `./scripts/aidev smoke`（10/10 本）全通過を確認する。
- [x] T3: 進捗台帳・親台帳の同期と `cross` 点検
      AC: AC5
      検証: `docs/migration/progress.json`（`T13.04.mobile-features`・`T13.04.accessibility` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` 通過と独立 `cross` taskcheck を確認する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_web_mobile_and_a11y.mjs`・`.aidev/config.yml` | Web モバイル画面操作・キーボード／支援機能操作・全スモーク実行 | `node scripts/smoke_web_mobile_and_a11y.mjs`、`./scripts/aidev smoke` |
| `docs/migration/progress.{json,md}`・親台帳 | 進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous` |
