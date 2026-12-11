# タスク分解: 通常更新時の状態スキーマ境界の正式受入（T11.03.future-schema）

## タスク
- [x] T1: `sodashitsu-domain`・`sodashitsu-persist` 単体試験の再確認と記録
      AC: AC1
      検証: `umask 077 && cargo test --release --locked -p sodashitsu-domain -p sodashitsu-persist --all-features` を実行し、全件 PASS を `test-result.md` へ記録する。
- [x] T2: `scripts/smoke_state_schema_boundary.py` 作成・実行と `.aidev/config.yml` 登録
      AC: AC2, AC3, AC4, AC5
      検証: 隔離状態ディレクトリ（`0700`・`umask 077`）で固定 release `soda` / `sodactl` を使い、`session.json`（将来 `schema_version: 2`・未知フィールド・破損 JSON）および `auth.json`（将来 `schema_version: 2`）の fail-closed 拒否＋元バイト列・`0600` 権限保全、および正常 `schema_version: 1` 復元後の再起動復旧・UUID 保持を検証する `scripts/smoke_state_schema_boundary.py` を作成し、`.aidev/config.yml` へ登録して `./scripts/aidev smoke` 全通過を確認する。
- [x] T3: 進捗台帳・親台帳の同期と `cross` 点検
      AC: AC5
      検証: `docs/migration/progress.json`（`T11.03.future-schema` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` 通過と独立 `cross` taskcheck を確認する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_state_schema_boundary.py`・`.aidev/config.yml` | 通常更新時の状態スキーマ境界検証・全スモーク実行 | `python3 scripts/smoke_state_schema_boundary.py`、`./scripts/aidev smoke` |
| `docs/migration/progress.json`・`docs/migration/progress.md`・親台帳 | 進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous` |
