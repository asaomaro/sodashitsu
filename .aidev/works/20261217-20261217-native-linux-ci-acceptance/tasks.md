# Tasks: 20261217-20261217-native-linux-ci-acceptance

- [ ] **T1: 非 WSL ネイティブ Linux 全配布スモークと GitHub Actions ワークフロー追加・CI 実行**
  - AC: AC1, AC2, AC3
  - 対象: `scripts/smoke_linux_native_release.py`, `.github/workflows/linux-native-acceptance.yml`
  - 検証: `python3 -m py_compile scripts/smoke_linux_native_release.py`、push 後 `gh run watch` で `linux-native-release`（コア＋全配布・更新復旧）および `linux-native-perf`（Node vs Rust 正式比較 5 シナリオ＋`protocol.py validate`）の全ジョブ PASS とアーティファクト取得
  - コミット & push

- [ ] **T2: 実測記録・台帳同期・`aidev smoke`・独立レビュー・`main` マージ**
  - AC: AC4
  - 対象: `docs/linux-release.md`, `docs/migration/performance.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, 親 `tasks.md`, 本ワーク `test-result.md`, `review.md`, `decisions.md`
  - 検証: `migration-progress.py --check --previous` PASS（`65.17/67 (97.3%), 211/225`）、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` 17/17 PASS、独立最終レビュー `FINDINGS: 0`、`./scripts/aidev verify --strict` PASS
  - コミット・push・`main` マージ・push
