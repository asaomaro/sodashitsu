# 仕様設計: 通常更新時の状態スキーマ境界の正式受入（T11.03.future-schema）

## 方針
既存の Rust 実装（`sodashitsu-domain`・`sodashitsu-persist`・`sodashitsu-server`）はすでに `schema_version != 1`・未知フィールド・破損 JSON を fail-closed 拒否し、原子的書込みで既存ファイルを保護している。本 work では製品コードへ不要な互換層・救済コードを追加せず、既存の単体試験再確認と隔離 release バイナリー実起動スモーク（`scripts/smoke_state_schema_boundary.py`）で AC1〜AC5 を検証し、進捗台帳を同期する。

## AC ごとの検証設計

### AC1: ドメイン・永続化単体試験
- `umask 077 && cargo test --release --locked -p sodashitsu-domain -p sodashitsu-persist --all-features` を実行し、`SessionDocument`・`Config`・`graph_links` の `schema_version` 不一致／未知フィールド／不正 JSON 拒否および原子書込み保全が全通過することを確認する。

### AC2: `session.json` スキーマ境界の fail-closed とファイル保全
- `scripts/smoke_state_schema_boundary.py` で `0700` 一時ディレクトリ・`umask(0o077)`・`SODA_*` 環境変数除去の隔離環境を作成し、固定 release `target/release/soda` / `target/release/sodactl`（または `SODA_TEST_FIXED_BIN_DIR`）を起動する。
- 初回起動後、`sodactl workspace create` で実ワークスペースとペインを作成し、返却された `workspace_id`・`pane_id`（UUID）を記録してサーバを正常停止する。
- 正常な `session.json` と `auth.json` のバイト列をメモリへ退避し、以下 3 ケースを順に `session.json` へ配置（`0600`）して `soda serve --state-dir <dir> --listen 127.0.0.1:0` を起動する:
  1. 将来スキーマ: 正常 JSON の `"schema_version":1` を `"schema_version":2` へ置換。
  2. 未知フィールド: 正常 JSON のトップレベルへ `"future_unknown_field":true` を追加。
  3. 破損 JSON: `b"{broken-json"`。
- いずれも `soda serve` がタイムアウト（15 秒）以内に非 0 終了すること、かつ終了後の `session.json` のバイト列とパーミッション（`0600`）が配置直前と完全一致（無変更・非削除・非上書き）することを確認する。

### AC3: `auth.json` スキーマ境界の fail-closed とファイル保全
- 正常な `session.json` を戻したうえで、`auth.json` の `"schema_version":1` を `"schema_version":2` へ置換（`0600`）して `soda serve` を起動する。
- `soda serve` が非 0 終了すること、かつ `auth.json` のバイト列とパーミッション（`0600`）が無変更保全されることを確認する。

### AC4: 正常 `schema_version: 1` 復元後の再起動復旧と UUID 保持
- 退避していた正常な `session.json`・`auth.json`（`0600`）を復元し、`soda serve` を再起動してログイン・`sodactl workspace list --json` を実行する。
- 初回作成した `workspace_id` と `pane_id` が再採番されずそのまま保持されていることを確認する。

### AC5: スモーク登録・進捗台帳同期
- `.aidev/config.yml` の `smokeCommands` へ `python3 scripts/smoke_state_schema_boundary.py` を追加し、`./scripts/aidev smoke` 全通過を確認する。
- `docs/migration/progress.json` の `T11.03.future-schema` を `status: "accepted"` へ更新（ベースライン `note`・`legacyStatus`・`weight` は不変更、`evidence`・`progressNote` のみ更新）し、`docs/migration/progress.md` を再生成、親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の `T11.03` 行を更新し、`python3 scripts/migration-progress.py --check --previous` を通過させる。

## 受け入れ基準との対応
- AC1: `sodashitsu-domain`・`sodashitsu-persist` 単体試験の全通過。
- AC2: `scripts/smoke_state_schema_boundary.py` による `session.json` 将来スキーマ・未知フィールド・破損 JSON の fail-closed 拒否および元バイト列・`0600` 保全。
- AC3: `scripts/smoke_state_schema_boundary.py` による `auth.json` 将来スキーマの fail-closed 拒否および元バイト列・`0600` 保全。
- AC4: 正常 `schema_version: 1` 復元後の再起動復旧と既存 UUID 保持確認。
- AC5: `.aidev/config.yml` 登録、`./scripts/aidev smoke` 通過、`docs/migration/progress.{json,md}`・親台帳同期および `migration-progress.py --check --previous` 通過。
