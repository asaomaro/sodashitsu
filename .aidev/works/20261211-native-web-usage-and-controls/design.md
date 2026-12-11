# 仕様設計: Web ダッシュボード利用状況・アカウント枠と作業先／タブ／グループ画面管理の正式受入（T13.03.usage / T13.03.other-controls）

## 方針
採用済み Vue（`web/adopted`、組込み release `soda` 配信）にはすでにダッシュボード画面（`DashboardView.vue` / `AccountCard.vue` / `UsageAnalytics.vue`）およびサイドバー／タブバーのワークスペース・手動グループ・タブ管理導線（`Sidebar.vue` / `TabBar.vue`）が結線されている。本 work では既存実装へ不要な管理画面や未承認候補画面（`WorkInspection` / `RegistrationEditor`）を追加せず、Web 契約単体試験と実 Chromium＋隔離 release `soda` による E2E スモーク `scripts/smoke_web_usage_and_controls.mjs` で AC1〜AC5 を検証し、進捗台帳を同期する。

## AC ごとの検証設計

### AC1: Web 契約単体試験
- `pnpm --dir web exec vitest run tests/agent-usage.test.ts tests/agent-usage-accounts.test.ts tests/child-usage.test.ts tests/usage-insights-providers.test.ts tests/workspace-organization.test.ts tests/organization-items.test.ts` を実行し全通過を確認する。

### AC2: ダッシュボード利用状況・アカウント枠 E2E（`scripts/smoke_web_usage_and_controls.mjs`）
- 隔離 `0700` 一時ディレクトリ（`HOME`・`XDG_*`・`CODEX_HOME`・`SODA_STATE`、`SODA_*` / `DISPLAY` / `WAYLAND_DISPLAY` 除去）を作成し、`CODEX_HOME/sessions/2026/12/11/rollout-2026-12-11T00-00-00-019d0000-0000-7000-8000-000000000001.jsonl` に Codex 利用枠フィクスチャ（`primary: 0.0%`・`secondary: 12.5%`・`plan_type: "plus"`）を配置したうえで、固定 release `target/release/soda` を起動する。
- 実 Chromium でログインし、ワークスペースを作成後、「状況」（ダッシュボード）画面を開く。
- 「アカウントの利用枠」セクションに Codex 利用枠カードが描画され、`Codex`・使用率（`12.5%` または丸め表示 `13%` 等の実フィクスチャ値）・プラン表示（`Plus` / `plus`）がいずれも AND 条件で実データ表示されること、かつ非エージェントペインに対して偽のエージェント利用行が捏造されないこと、`pageerror` 0 件・レガシー URL（`/api/login`・`/api/session`・`/ws` 等）要求 0 件であることを確認する。
- 「端末」画面へ戻り、実 PTY へコマンドを実行して出力ファイル生成を確認する。

### AC3: 作業先・手動グループ・タブ管理 E2E（`scripts/smoke_web_usage_and_controls.mjs`）
- 同じ実 Chromium セッションで以下をすべて実行する:
  1. サイドバーの新規メニュー（`button[data-sidebar-act="new"]`）からワークスペースを作成。
  2. サイドバーの新規メニューから手動グループ（例: `SmokeGroup`）を作成。
  3. タブバーから新規タブを追加し、元のタブと新規タブを切替。
  4. `page.reload()` を実行し、リロード後も作成したワークスペース・手動グループ表示・複数タブ構成が保持されていることを確認。
  5. 同じ起動中 `soda` に対し `sodactl login`＋`sodactl workspace organize list`・`sodactl state` を実行し、UI で作成したワークスペース・グループ名・複数タブがサーバ側永続状態と一致することを確認。
  6. リロード後のアクティブ端末で実 PTY へコマンドを実行して出力ファイル生成を確認。

### AC4: スモーク登録
- `.aidev/config.yml` の `smokeCommands` へ `node scripts/smoke_web_usage_and_controls.mjs` を追加し、`./scripts/aidev smoke`（8/8 本）全通過を確認する。

### AC5: 進捗台帳同期
- `docs/migration/progress.json` の `T13.03.usage` および `T13.03.other-controls` を `status: "accepted"` へ更新（ベースライン `note`・`legacyStatus`・`weight` 不変更、`evidence`・`progressNote` 更新）、`docs/migration/progress.md` 再生成、親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の `T13.03` 行更新、`python3 scripts/migration-progress.py --check --previous` 通過を確認する。

## 受け入れ基準との対応
- AC1: Web 利用状況・アカウント枠・ワークスペース整理 Vitest 単体試験の全通過。
- AC2: `scripts/smoke_web_usage_and_controls.mjs` によるダッシュボードアカウント利用枠実表示・非エージェントペイン非捏造・`pageerror=0`・端末復帰後実 PTY 入力確認。
- AC3: `scripts/smoke_web_usage_and_controls.mjs` によるワークスペース作成・手動グループ作成・タブ追加／切替・リロード後復元・`sodactl` サーバ状態一致・実 PTY 入力継続確認。
- AC4: `.aidev/config.yml` 登録と `./scripts/aidev smoke`（8/8 本）全通過。
- AC5: `docs/migration/progress.{json,md}`・親台帳同期および `migration-progress.py --check --previous` 通過。
