# Tasks: native-final-acceptance (`T12.01` / `T12.02`)

- [x] **T1: 最終配布物 SHA-256 照合・別 worktree 統合スモーク・AC1〜AC17 統合受入マトリクス作成**
  - AC: AC1
  - 対象: `.aidev/works/20261115-native-sodashitsu/native-final-acceptance/{test-result.md,decisions.md}`
  - 検証: 配布バイナリ 7 本の SHA-256 照合 + 別 worktree（`d0fab590`）での `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke 20261115-native-sodashitsu`（17/17 PASS、4m25s）+ AC1〜AC17 全項目対照表（macOS 14 件・非 WSL Linux ネイティブ 4 件の未実測境界明示）
  - コミット & push

- [x] **T2: 台帳・文書同期・独立最終レビュー・`verify --strict`・`main` マージおよび GitHub 最終同期**
  - AC: AC2, AC3, AC4
  - 対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `docs/migration/policy.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261115-native-sodashitsu/native-final-acceptance/{review.md,tasks.md,test-result.md}`
  - 検証: `python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-final-acceptance.json` PASS（`64.73/67 (96.6%), 207/225`）、独立最終レビュー `FINDINGS: 0`、`./scripts/aidev verify --strict` PASS、`main` `--no-ff` マージ & `origin main` 一致照合
  - コミット・push・`main` マージ・push
