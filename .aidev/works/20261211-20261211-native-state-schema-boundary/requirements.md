# 要件定義: 通常更新時の状態スキーマ境界の正式受入（T11.03.future-schema）

## 目的
`docs/migration/progress.json` の未受入段階 `T11.03.future-schema`（通常更新時の状態スキーマ境界を確認する）について、現行 Rust state 形式（`schema_version: 1`）と差のある状態ファイル（未知の将来 `schema_version`、未知フィールド、破損 JSON）が生じた場合の fail-closed 拒否・元ファイル保全・正常状態への復旧を、ドメイン／永続化単体試験と固定 release バイナリー実起動スモークで検証し正式受入する。

## スコープ
- 対象:
  1. `sodashitsu-domain` / `sodashitsu-persist` のスキーマ版・未知フィールド・破損形状拒否および原子書込み保全の単体試験再確認。
  2. 固定 release バイナリー（`target/release/soda`・`target/release/sodactl`）による隔離状態ディレクトリ（`0700`・`umask 077`）での実起動スモーク `scripts/smoke_state_schema_boundary.py` の追加と `.aidev/config.yml` `smokeCommands` 登録。
     - `session.json`（将来 `schema_version: 2`、未知フィールド追加、破損 JSON）に対する起動時 fail-closed 拒否（非 0 終了）と元バイト列・パーミッション（`0600`）の無変更保全。
     - `auth.json`（将来 `schema_version: 2`）に対する起動時 fail-closed 拒否と元バイト列・パーミッション保全。
     - 正常な `schema_version: 1` ファイル復元後の再起動で、既存のワークスペース・ペイン UUID を再採番せずそのまま復旧できることの確認。
  3. `docs/migration/progress.json`（`T11.03.future-schema` → `accepted`、`progressNote` 追記、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の同期。
- 非対象（残差として明記）:
  - Node 版旧形式からの自動変換・救済（`AGENTS.md` 方針により本体へ組み込まない）。
  - Windows / macOS 実機、Linux ネイティブ実機全配布（`T11.03.linux-native` / `T11.03.wsl-full` / `T11.03.windows` / `T11.03.macos` は別段階）。

## 受け入れ基準
- [ ] AC1: `sodashitsu-domain` および `sodashitsu-persist` のスキーマ版・不正形状拒否・原子保存単体試験が `--release --locked` で全通過している。
- [ ] AC2: 隔離 release `soda serve` に対し、`session.json` の将来 `schema_version: 2`・未知フィールド・破損 JSON を配置した起動がいずれも fail-closed（非 0 終了）で拒否され、対象ファイルのバイト列と `0600` 権限が変更・上書き・削除されない。
- [ ] AC3: 隔離 release `soda serve` に対し、`auth.json` の将来 `schema_version: 2` を配置した起動が fail-closed（非 0 終了）で拒否され、`auth.json` のバイト列と `0600` 権限が変更・上書き・削除されない。
- [ ] AC4: 正常な `schema_version: 1` の `session.json`・`auth.json` を復元した再起動で `soda serve` が正常起動し、既存ワークスペース／ペイン UUID が再採番されず保持されていることを `sodactl` で確認できる。
- [ ] AC5: `scripts/smoke_state_schema_boundary.py` を `.aidev/config.yml` `smokeCommands` に登録し `./scripts/aidev smoke` が全通過し、`docs/migration/progress.json`（`T11.03.future-schema` → `accepted`）・`docs/migration/progress.md`・親台帳が同期され `python3 scripts/migration-progress.py --check --previous` を通過する。
