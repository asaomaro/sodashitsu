# 仕様設計: sodactl 対応コマンド全体の契約・利用手順照合（T9.01.command-contract）

## 方針
既存の `sodactl` 実装は統一された終了コード（`0` 成功・`1` 観測不能／実行時エラー・`2` 入力／引数不正・`3` 認証拒否）、JSON 1 行出力（成功時 stdout・失敗時 stderr で stdout 空）、環境変数（`SODA_TOKEN` / `SODA_SESSION`）、および `docs/sodactl.md` 利用手順を備えている。本 work では既存実装へ不要な仕様追加をせず、`sodactl` クレート全試験・実 release バイナリー契約スモーク・`docs/sodactl.md` 照合で AC1〜AC5 を検証し、進捗台帳を同期する。

## AC ごとの検証設計

### AC1: `sodactl` クレート単体・結合試験
- `umask 077 && CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodactl` を実行し、全単体・結合試験が 0 failed であることを確認する。

### AC2: 失敗契約スモーク（`scripts/smoke_sodactl_command_contract.py`）
- 隔離 `0700` 一時ディレクトリ・`umask(0o077)`・`SODA_*` 環境変数除去の環境で固定 release `target/release/soda`・`target/release/sodactl`（または `SODA_TEST_FIXED_BIN_DIR`）を起動する。
- 以下の失敗ケースで、終了コード・stdout 空・stderr 単一行 JSON パース可能を検証する:
  1. 未知サブコマンド（`sodactl no-such-subcommand`）→ 終了 `2`、stdout 空、stderr 有効 JSON 1 行。
  2. 非 loopback 平文 HTTP URL（`sodactl state --url http://example.invalid:3000`、`SODA_SESSION` 付与）→ 終了 `2`、stdout 空、stderr 有効 JSON 1 行。
  3. 誤トークンログイン（`sodactl login --url <url>`、`SODA_TOKEN=wrong`）→ 終了 `3`、stdout 空、stderr 有効 JSON 1 行。
  4. 無効セッションでの主要管理コマンド全 8 種（`state`・`workspace list`・`workspace organize list`・`ext list`・`machine list`・`agent list`・`agent integrations --json`・`graph show --json`、`SODA_SESSION` に不正値）→ すべて終了 `3`、stdout 空、stderr 有効 JSON 1 行。
  5. `sodactl logout --url <url>` 実行後、旧セッションでの `sodactl session --url <url>` → 終了 `3`、stdout 空、stderr 有効 JSON 1 行。

### AC3: 成功契約スモーク（`scripts/smoke_sodactl_command_contract.py`）
- 隔離 `soda serve` に対し、`login` が終了 `0`＋43 文字セッション値 1 行を返し、その他の対象コマンドすべてが終了 `0`・stdout 有効 JSON 1 行（改行除き単一行 JSON としてパース可能）を返すことを確認する:
  - `sodactl login --url <url>`（`SODA_TOKEN`）→ 43 文字の base64url セッション値 1 行を取得。
  - 取得セッション（`SODA_SESSION`）で `session`、`state`、`workspace list`、`workspace organize list`、`ext list`、`machine list`、`agent list`、`agent integrations --json`、`graph show --json`、`logout`。
  - オフライン診断 `sodactl debug frame-inspect --hex 00000000`（または有効な最小フレーム 16 進列）→ 終了 `0`＋有効 JSON。

### AC4: `docs/sodactl.md` と実バイナリー契約の照合
- `docs/sodactl.md` の終了コード（`0/1/2/3`）・環境変数（`SODA_TOKEN` / `SODA_SESSION`）・JSON 出力契約・主要コマンド体系を、実 release `sodactl` の usage 出力およびスモーク実測結果と照合し、齟齬があれば `docs/sodactl.md` を最小補正する。

### AC5: スモーク登録・進捗台帳同期
- `.aidev/config.yml` の `smokeCommands` へ `python3 scripts/smoke_sodactl_command_contract.py` を登録し `./scripts/aidev smoke`（7/7 本）全通過を確認する。
- `docs/migration/progress.json` の `T9.01.command-contract` を `accepted` 化（ベースライン定義不変、`evidence`・`progressNote` 更新）、`docs/migration/progress.md` 再生成、親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の `T9.01` 行更新、`python3 scripts/migration-progress.py --check --previous` 通過を確認する。

## 受け入れ基準との対応
- AC1: `cargo test --release --locked -p sodactl` の全通過。
- AC2: `scripts/smoke_sodactl_command_contract.py` による終了 `2`/`3`・空 stdout・stderr JSON 1 行契約の検証。
- AC3: `scripts/smoke_sodactl_command_contract.py` による `login`〜`logout`・主要管理コマンド・`debug frame-inspect` の終了 `0`＋JSON 契約の検証。
- AC4: `docs/sodactl.md` と実バイナリー usage / 実測契約の照合。
- AC5: `.aidev/config.yml` 登録、`./scripts/aidev smoke` 全通過、進捗台帳・親台帳同期および `migration-progress.py --check --previous` 通過。
