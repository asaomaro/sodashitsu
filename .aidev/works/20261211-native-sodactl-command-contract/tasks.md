# タスク分解: sodactl 対応コマンド全体の契約・利用手順照合（T9.01.command-contract）

## タスク
- [x] T1: `sodactl` クレート全試験の再確認
      AC: AC1
      検証: `umask 077 && CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodactl` の全通過を確認し `test-result.md` に記録する。
- [x] T2: `scripts/smoke_sodactl_command_contract.py` 作成・実行、`docs/sodactl.md` 照合、`.aidev/config.yml` 登録
      AC: AC2, AC3, AC4, AC5
      検証: 隔離 `0700` 環境で固定 release `soda` / `sodactl` を使い、失敗契約（終了 `2`/`3`・空 stdout・stderr JSON 1 行）および成功契約（`login`〜`logout`・主要管理コマンド全 8 種・`debug frame-inspect` の終了 `0`＋単一行 JSON）を確認する `scripts/smoke_sodactl_command_contract.py` を作成し、実 `sodactl` usage とスモーク実測結果を `docs/sodactl.md` と照合（齟齬があれば最小補正）したうえで `.aidev/config.yml` へ登録し `./scripts/aidev smoke`（7/7 本）全通過を確認する。
- [x] T3: 進捗台帳・親台帳の同期と `cross` 点検
      AC: AC5
      検証: `docs/migration/progress.json`（`T9.01.command-contract` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` 通過と独立 `cross` taskcheck を確認する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_sodactl_command_contract.py`・`.aidev/config.yml` | `sodactl` 契約スモーク・全スモーク実行 | `python3 scripts/smoke_sodactl_command_contract.py`、`./scripts/aidev smoke` |
| `docs/sodactl.md`（差分時のみ） | CLI 利用者手順 | 実 `sodactl` usage・契約スモークとの照合 |
| `docs/migration/progress.{json,md}`・親台帳 | 進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous` |
