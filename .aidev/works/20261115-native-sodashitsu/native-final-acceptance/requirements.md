# Requirements: native-final-acceptance (`T12.01` / `T12.02`)

## 背景とユーザー決定（2026-12-17）
- 本環境（Linux WSL2/X11/Wayland + Windows 11）で実施可能な 204/225 段階（`63.56/67 = 94.9%`）がすべて受入済みとなった。
- ユーザーより 2026-12-17 に「現時点の対応環境で完成させます。TypeScript版も実機確認は同様にできていません。」との明示指示を受領した。
- これに基づき、**現時点の対応環境（Linux WSL2/X11/Wayland + Windows 11）での製品完成**として `T12.01.product-acceptance`・`T12.01.final-review`・`T12.02.final-sync` を実施・受入する。
- **誠実性境界**: 未実測の macOS 実機（14 段階）および非 WSL Linux ネイティブ実機（4 段階）は受入済みへ捏造せず、`docs/migration/progress.json` で `remaining` のまま保持し、提供水準と未実測境界を明記する。

## 受け入れ基準
- **AC1（AC1〜AC17 統合照合と最終配布物スモーク）**: 親 `requirements.md` の AC1〜AC17 全項目について、実装・検証・文書・未実測境界（macOS 14 件・非 WSL Linux ネイティブ 4 件）の根拠マトリクスを作成し、コミット済み差分を別 worktree で検証する `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17、初回移行監査 `smoke_no_initial_migration.py` 含む）および主要リリースバイナリ SHA-256 を照合して PASS すること。
- **AC2（台帳・親文書・提供水準同期）**: `docs/migration/progress.json` で `T12.01.product-acceptance`・`T12.01.final-review`・`T12.02.final-sync` のみを `accepted` とし（原文 `note` 保持、macOS 14 件・Linux ネイティブ 4 件は `remaining` 不変）、`docs/migration/progress.md`・`docs/migration/policy.md`（現時点対応環境での完成判断追記）・親 `tasks.md`（T12.01/T12.02 行更新）を同期し、`python3 scripts/migration-progress.py --check --previous ...` が通ること。
- **AC3（独立最終レビューと strict 検証）**: 独立最終レビュー（`research` subagent）で最終差分・AC1〜AC17 マトリクス・未実測境界の誠実性・検証証拠を点検して `FINDINGS: 0`（指摘時は修正再レビューで `FINDINGS: 0`）を得て、`review.md` と `./scripts/aidev verify --strict`（exit 0）を記録すること。
- **AC4（履歴維持マージと GitHub 最終同期）**: タスク別コミット履歴を維持して作業ブランチを `origin` へ push し、`main` へ `--no-ff` マージして `origin main` へ push し、`git rev-parse HEAD == origin/main` および `git status` のクリーン（未追跡 `node_modules/` を除く）を照合すること。
