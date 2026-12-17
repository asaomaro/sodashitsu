# Tasks: 20261217-20261217-native-linux-ci-acceptance

- [x] **T1: 非 WSL ネイティブ Linux 全配布スモークと GitHub Actions ワークフロー追加・CI 実行**
  - AC: AC1, AC2, AC3
  - 対象: `scripts/smoke_linux_native_release.py`, `.github/workflows/linux-native-acceptance.yml`, `tools/perf/node_reference_artifact.py`, `tools/perf/linux_paired_idle.py`
  - 検証: GitHub Actions `ubuntu-latest` 実行 `50070502887`（コア＋全配布・更新復旧 PASS）、`50071629178`（`perf-fast` 4 シナリオ PASS）、`50060126030`（`perf-idle` 18 試行 PASS）全 30/30 マニフェスト検証通過
  - コミット & push

- [x] **T2: 実測記録・台帳同期・`aidev smoke`・レビュー・`main` マージ**
  - AC: AC4
  - 対象: `docs/linux-release.md`, `docs/migration/performance.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, 親 `tasks.md`, 本ワーク `test-result.md`, `review.md`, `decisions.md`
  - 検証: `migration-progress.py --check --previous` PASS（`65.29/67 (97.5%), 211/225`）、`./scripts/aidev verify --strict` PASS
  - コミット・push・`main` マージ・push
