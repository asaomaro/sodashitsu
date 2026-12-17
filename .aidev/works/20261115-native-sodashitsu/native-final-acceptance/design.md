# Design: native-final-acceptance (`T12.01` / `T12.02`)

## 1. スコープと不変条件
- 製品コードの挙動変更は行わない（最終配布物・文書・台帳・検証証拠の統合受入と最終同期に限定する）。
- macOS 実機（14 段階）および非 WSL Linux ネイティブ実機（4 段階）は実機未測定のまま `status: "remaining"` を維持する。TypeScript 版も同環境の実機確認が未実施であることを踏まえ、2026-12-17 のユーザー判断に基づき「現時点の対応環境（Linux WSL2/X11/Wayland + Windows 11）での製品完成」として `T12.01`（`product-acceptance` / `final-review`）と `T12.02`（`final-sync`）を完了させる。
- 目標進捗: 受入段階 `204/225` → **`207/225`**（受入重み `63.56/67 (94.9%)` → **`64.73/67 (96.6%)`**、完全受入行 `51/67 (76.1%)` → **`53/67 (79.1%)`**、残存 18 段階＝macOS 14 + 非 WSL Linux ネイティブ 4）。

## 2. 検証設計
- **AC1**:
  - 親 `requirements.md` の AC1〜AC17 それぞれについて、最新の受入済みワーク・スモーク・文書・実測バイナリ SHA-256・未実測境界を `test-result.md` に対照表として記録する。
  - コミット済み最新 `main`（`d0fab590`）の別 worktree（`git worktree add --detach`）を作成し、既存 `target/release/` バイナリを用いて `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17 本、`smoke_no_initial_migration.py` 含む）を実行し、結果を記録した上で worktree を削除する。
- **AC2**:
  - `/tmp/prev-progress-final-acceptance.json` に更新前スナップショットを保存。
  - `docs/migration/progress.json` の `T12.01.product-acceptance`, `T12.01.final-review`, `T12.02.final-sync` を `accepted` へ更新し、原文 `note` を保持、`progressNote` に 2026-12-17 のユーザー完成判断と未実測境界（macOS 14 / Linux ネイティブ 4 不変）を明記。
  - `docs/migration/progress.md` の生成区間を再生成し、`python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-final-acceptance.json` で検証。
  - `docs/migration/policy.md` と親 `.aidev/works/20261115-native-sodashitsu/tasks.md`（`T12.01`, `T12.02` 行およびサマリ）を同期。
- **AC3**:
  - `research` サブエージェントによる独立最終レビューを実施し、`FINDINGS: 0` を `review.md` へ記録。
  - `./scripts/aidev verify --strict` を通過させる。
- **AC4**:
  - T1・T2 を個別コミットして `origin/feature/native-final-acceptance` へ push し、`main` へ `--no-ff` マージして `origin main` へ push。
  - `git rev-parse HEAD` と `git rev-parse origin/main` の一致を確認し、履歴改変（squash/rebase/force push）が無いことを確認する。
