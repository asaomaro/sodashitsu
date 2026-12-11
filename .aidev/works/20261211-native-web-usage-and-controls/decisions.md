# 判断ログ（autonomous）: Web ダッシュボード利用状況・アカウント枠と作業先／タブ／グループ画面管理の正式受入（T13.03.usage / T13.03.other-controls）

## D1: 採用済み Vue の実ブラウザ E2E による正式受入
- 判断: `20261205-native-web-design-parity` で採用済み Vue が本番組込み済みであり、ダッシュボード（利用状況・アカウント枠）およびサイドバー／タブバーのワークスペース・手動グループ・タブ管理導線もすでに結線されているため、製品コード追加を行わず、Vitest 契約単体試験と実 Chromium＋隔離 release `soda` E2E スモーク（`scripts/smoke_web_usage_and_controls.mjs`）で `T13.03.usage`・`T13.03.other-controls` を正式受入する。
- 根拠: `AGENTS.md`（既存の型・API・試験を再利用し、未接続外観のみの受入や未承認候補画面の自動本採用を避ける）および `.aidev/conventions/e2e-observe-browser.md`。

## D2: 進捗台帳ベースライン維持と残差分離
- 判断: `docs/migration/progress.json` はベースライン定義（`note`・`legacyStatus`・`weight`）を変更せず、`T13.03.usage`・`T13.03.other-controls` の `status`・`evidence`・`progressNote` のみ更新する。`T13.03.remote-operations` および `T13.03.conversation-actions` は `remaining` を維持する。
- 根拠: `AGENTS.md`。
