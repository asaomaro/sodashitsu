# 要件定義: Web ダッシュボード利用状況・アカウント枠と作業先／タブ／グループ画面管理の正式受入（T13.03.usage / T13.03.other-controls）

## 目的
`docs/migration/progress.json` の未受入段階 `T13.03.usage`（利用状況とアカウント枠を確認する）および `T13.03.other-controls`（作業先・タブ・エージェントの残る画面管理を使う）について、採用済み Vue（`web/adopted`・組込み release `soda` 配信）と実 Chromium ブラウザおよび契約単体試験でエンドツーエンドに検証し正式受入する。

## スコープ
- 対象:
  1. Web 契約単体試験（利用状況・アカウント枠・利用分析・ワークスペース整理関連の Vitest スイート）の再確認。
  2. 固定 release バイナリー（`target/release/soda`・`target/release/sodactl`）＋実 Chromium（Playwright）による隔離 E2E スモーク `scripts/smoke_web_usage_and_controls.mjs` の作成と `.aidev/config.yml` `smokeCommands` 登録（`.aidev/conventions/e2e-observe-browser.md` 準拠: 実ブラウザ・`pageerror` 0・レガシー URL 要求 0）:
     - **利用状況とアカウント枠（`T13.03.usage`）**: 隔離 `CODEX_HOME` に Codex 利用枠 rollout フィクスチャを配置した状態で組込み Vue にログインし、「状況」（ダッシュボード）画面を開いて、`agent_usage_accounts` 経由の実アカウント利用枠（`Codex` / `12.5%` / プラン表示）とペイン別利用状況領域が捏造・例外なく描画されること、および「端末」画面へ戻って実 PTY 入力が継続できることを確認する。
     - **作業先・タブ・手動グループ画面管理（`T13.03.other-controls`）**: 採用済み Vue のサイドバーおよびタブバーから、(1) ワークスペース作成、(2) 手動グループ作成、(3) タブ追加と切替、(4) ページリロード後の構成復元をすべて実行し、実サーバ側の状態（`sodactl workspace organize list` / `sodactl state`）とリロード後のブラウザ表示が一致し、切替・リロード後も実 PTY へ入力できることを確認する。
  3. `docs/migration/progress.json`（`T13.03.usage`・`T13.03.other-controls` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の同期。
- 非対象（残差として明記）:
  - 遠隔 SSH 機器のダッシュボード・管理操作（`T13.03.remote-operations`）、および残る会話・エージェント画面操作（`T13.03.conversation-actions`）は別段階として `remaining` を維持する。
  - 固定 TS 版に存在しない任意の work binding GUI の新設は行わない（既存の `T13.03.other-controls` 方針を踏襲）。
  - 利用者承認待ち候補画面（`WorkInspection` / `RegistrationEditor`）は本採用しない（`AGENTS.md` 準拠）。

## 受け入れ基準
- [ ] AC1: Web 利用状況・アカウント枠・ワークスペース整理関連の Vitest 単体試験が `pnpm --dir web exec vitest run ...` で全通過している。
- [ ] AC2: 隔離 release `soda` ＋実 Chromium（`scripts/smoke_web_usage_and_controls.mjs`）で、「状況」（ダッシュボード）画面に隔離 `CODEX_HOME` フィクスチャ由来のアカウント利用枠および非エージェントペイン利用状況領域が捏造・例外なく表示され、`pageerror` 0・レガシー URL 要求 0 であり、端末画面へ戻って実 PTY 入力できる。
- [ ] AC3: 隔離 release `soda` ＋実 Chromium（`scripts/smoke_web_usage_and_controls.mjs`）で、採用済み Vue 画面からワークスペース作成・手動グループ作成・タブ追加・タブ切替をすべて実行し、ページリロード後も同じ構成が保持され、サーバ側 `sodactl` 観測結果と一致し、実 PTY 入力が継続できる。
- [ ] AC4: `scripts/smoke_web_usage_and_controls.mjs` を `.aidev/config.yml` `smokeCommands` に登録し `./scripts/aidev smoke`（8/8 本）が全通過する。
- [ ] AC5: `docs/migration/progress.json`（`T13.03.usage`・`T13.03.other-controls` → `accepted`、`progressNote` 追記、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` を通過する。
