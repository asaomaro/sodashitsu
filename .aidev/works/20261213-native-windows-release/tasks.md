# タスク計画: Windows 11 向け製品配布・導入・通常更新・障害復旧（T11.01.windows / T11.03.windows）

## タスク
- [x] T1: Windows 11 配布ドキュメント・パッケージャー・実機スモークスクリプト作成と検証実行
      AC: AC1, AC2, AC3
      対象: `docs/windows-release.md`, `scripts/package-windows.py`, `scripts/smoke_windows_release.py`
      検証: `docs/windows-release.md` を作成し、`scripts/package-windows.py` で 3 バイナリー同梱 zip を生成、Windows 11 実機上で `python3 scripts/smoke_windows_release.py` を実行して v1/v2 アーカイブ検証・既存上書き拒否・v1 新規導入＆3 バイナリー実機動作・v1→v2 通常更新（セッション/ワークスペース/PTY 保持）・破損更新拒否＆既存導入/状態 SHA-256 保全＆継続利用/`logout` 失効を確認する。
- [ ] T2: 台帳同期・標準スモーク・独立最終レビュー・マージ
      AC: AC4
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261213-native-windows-release/{decisions,test-result,review}.md`
      検証: `T11.01.windows` と `T11.03.windows` のみを `accepted` に同期し、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `docs/windows-release.md`・`scripts/package-windows.py`・`scripts/smoke_windows_release.py` | Windows 11 配布アーカイブ生成・導入・通常更新・障害復旧・3 バイナリー実機動作 | `python3 -m py_compile scripts/package-windows.py scripts/smoke_windows_release.py`、`python3 scripts/smoke_windows_release.py` |
| `docs/migration/progress.{json,md}`・親台帳 | 進捗集計・標準スモーク整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、`./scripts/aidev verify --strict` |
