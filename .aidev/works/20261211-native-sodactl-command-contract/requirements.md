# 要件定義: sodactl 対応コマンド全体の契約・利用手順照合（T9.01.command-contract）

## 目的
`docs/migration/progress.json` の未受入段階 `T9.01.command-contract`（対応コマンド全体の結果と利用手順を照合する）について、`sodactl` クレート単体試験、`docs/sodactl.md` と実バイナリー usage/終了コード/JSON 出力契約の照合、および固定 release バイナリー（`soda`・`sodactl`）による隔離実起動スモークで検証し正式受入する。

## スコープ
- 対象:
  1. `sodactl` クレートの `--release --locked` 全単体・結合試験の再確認。
  2. 固定 release バイナリー（`target/release/soda`・`target/release/sodactl`）による隔離環境（`0700`・`umask 077`・`SODA_*` 除去）での契約スモーク `scripts/smoke_sodactl_command_contract.py` の作成と `.aidev/config.yml` `smokeCommands` 登録:
     - 入力不正（未知サブコマンド・非 loopback HTTP URL 等）: 終了コード `2`、標準出力空、標準エラーに JSON 1 行。
     - 認証 (`login` / `session` / `logout`): 正常ログイン終了 `0`＋43 文字セッション値 1 行、誤トークン終了 `3`＋JSON、`logout` 後の旧セッション拒否終了 `3`。
     - 主要管理コマンド（`state`・`workspace list`・`workspace organize list`・`ext list`・`machine list`・`agent list`・`agent integrations --json`・`graph show --json`）: 正常時終了 `0`＋JSON 1 行、無効セッション時終了 `3`＋空 stdout＋エラー JSON 1 行。
     - オフライン診断（`debug frame-inspect`）: 正常終了 `0`＋JSON。
  3. `docs/sodactl.md` と実 `sodactl` バイナリーの終了コード（`0/1/2/3`）・環境変数（`SODA_TOKEN` / `SODA_SESSION`）・JSON 出力契約の照合（差分があれば `docs/sodactl.md` を最小補正）。
  4. `docs/migration/progress.json`（`T9.01.command-contract` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の同期。
- 非対象（残差として明記）:
  - Windows / macOS 実機での CLI 起動・認証・終了（`T9.01.windows` / `T9.01.macos` は別段階）。
  - 実 OpenSSH 遠隔機器操作（`T9.04.remote` は別段階）。

## 受け入れ基準
- [ ] AC1: `sodactl` クレートの単体・結合試験が `umask 077 && cargo test --release --locked -p sodactl` で全通過している。
- [ ] AC2: 隔離 release `soda` / `sodactl` に対し、入力不正・非 loopback HTTP 拒否（終了 `2`）、誤トークン・無効セッション・`logout` 後失効（終了 `3`）、標準出力空・標準エラー JSON 1 行の失敗契約が `scripts/smoke_sodactl_command_contract.py` で確認できる。
- [ ] AC3: 隔離 release `soda` / `sodactl` に対し、`login`（終了 `0`＋43 文字セッション 1 行）および `session`・`state`・`workspace list`・`workspace organize list`・`ext list`・`machine list`・`agent list`・`agent integrations --json`・`graph show --json`・`logout`・`debug frame-inspect` の成功契約（終了 `0`＋検証可能 JSON 1 行出力）が `scripts/smoke_sodactl_command_contract.py` で確認できる。
- [ ] AC4: `docs/sodactl.md` の記載と実 `sodactl` バイナリーの終了コード・環境変数・コマンド契約に齟齬がないことを照合・確認している。
- [ ] AC5: `scripts/smoke_sodactl_command_contract.py` を `.aidev/config.yml` `smokeCommands` に登録し `./scripts/aidev smoke` 全通過、`docs/migration/progress.{json,md}`・親台帳同期および `python3 scripts/migration-progress.py --check --previous` を通過する。
