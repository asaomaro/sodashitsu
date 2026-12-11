# タスク分解: Web ダッシュボード利用状況・アカウント枠と作業先／タブ／グループ画面管理の正式受入（T13.03.usage / T13.03.other-controls）

## タスク
- [x] T1: Web 利用状況・アカウント枠・ワークスペース整理 Vitest 単体試験の再確認
      AC: AC1
      検証: `pnpm --dir web exec vitest run tests/agent-usage.test.ts tests/agent-usage-accounts.test.ts tests/child-usage.test.ts tests/usage-insights-providers.test.ts tests/workspace-organization.test.ts tests/organization-items.test.ts` の全通過を確認し `test-result.md` へ記録する。
- [x] T2: 実 Chromium E2E スモーク `scripts/smoke_web_usage_and_controls.mjs` 作成・実行と `.aidev/config.yml` 登録
      AC: AC2, AC3, AC4
      検証: 隔離 `0700` 環境＋`CODEX_HOME` フィクスチャで固定 release `soda` / `sodactl` と実 Chromium を起動し、(1) ダッシュボード画面での Codex アカウント利用枠（`Codex`・使用率・プラン）の AND 検証・非エージェントペイン非捏造・`pageerror` 0 件・レガシー URL 要求 0 件・端末復帰後実 PTY 入力、(2) 採用済み Vue からのワークスペース作成・手動グループ作成・タブ追加／切替・リロード後復元・`sodactl` 永続状態突合・実 PTY 入力継続を確認し、`.aidev/config.yml` へ登録して `./scripts/aidev smoke`（8/8 本）全通過を確認する。
- [x] T3: 進捗台帳・親台帳の同期と `cross` 点検
      AC: AC5
      検証: `docs/migration/progress.json`（`T13.03.usage`・`T13.03.other-controls` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` 通過と独立 `cross` taskcheck を確認する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_web_usage_and_controls.mjs`・`.aidev/config.yml` | Web ダッシュボード利用状況・アカウント枠・ワークスペース／グループ／タブ画面操作・全スモーク実行 | `node scripts/smoke_web_usage_and_controls.mjs`、`./scripts/aidev smoke` |
| `docs/migration/progress.{json,md}`・親台帳 | 進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous` |
