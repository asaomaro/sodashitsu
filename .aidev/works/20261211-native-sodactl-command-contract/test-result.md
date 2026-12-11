# テスト結果: sodactl 対応コマンド全体の契約・利用手順照合（T9.01.command-contract）

## 実行したもの
- 対象 HEAD: `542bd11d`（`feature/native-sodactl-command-contract` 未コミット差分あり）
- `rustfmt --edition 2024 --config skip_children=true --check crates/sodactl/src/agent_integrations.rs crates/sodactl/tests/agent_integrations_cli.rs` — exit 0
- `umask 077 && CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodactl`（所有者検査テスト `plugin_managed` の user namespace UID 変化を回避する `AGENTS.md` 規定に従い実 UID 環境で実行） — 21 suites / 209 passed / 0 failed / 0 skipped
- 固定 release バイナリー（`sodactl` SHA `24f2a31a3b873f2fcc7f88c12be7ac6eaa13103238bfadec4de97b36f5c3a375`、`soda` SHA `adda83c3d5e0f68db9d706556998c6ccc638b3731bbeb88bf44257fb16a6e267`）による `python3 scripts/smoke_sodactl_command_contract.py` — exit 0
  - `ok sodactl command contract smoke (exit 2 input/non-loopback, exit 3 auth/logout-revocation, exit 0 single-line JSON across login/session/8 mgmt/logout/debug)`

## 受け入れ基準ごとの判定
- AC1: pass — `sodactl` クレート全 21 スイート 209 試験が `--release --locked` で 0 failed。
- AC2: pass — `scripts/smoke_sodactl_command_contract.py` で未知サブコマンド・非 loopback HTTP URL（終了 `2`）、誤トークン・無効セッション（管理コマンド 8 種すべて）・`logout` 後旧セッション（終了 `3`）のすべてで stdout 空・stderr 単一行 JSON 契約を確認。
- AC3: pass — `scripts/smoke_sodactl_command_contract.py` で `login`（終了 `0`＋43 文字セッション 1 行）・`session`・`state`・`workspace list`・`workspace organize list`・`ext list`・`machine list`・`agent list`・`agent integrations --json`・`graph show --json`・`logout`・`debug frame-inspect` の終了 `0`＋検証可能 JSON 出力を確認。
- AC4: pass — `docs/sodactl.md` へ `## ログイン・セッションと共通契約` 節を追記し、実 `sodactl` の usage・終了コード（`0/1/2/3`）・環境変数（`SODA_TOKEN` / `SODA_SESSION`）・JSON 出力契約と照合一致させた。
- AC5: pass — `.aidev/config.yml` へ `python3 scripts/smoke_sodactl_command_contract.py` を登録し、`./scripts/aidev smoke`（7/7 本、下記参照）および `python3 scripts/migration-progress.py --check --previous` を通過。

## 失敗の証跡（回帰負対照を含む）
- 負対照実験（`crates/sodactl/src/agent_integrations.rs` のみ `HEAD` へ仮戻しし、更新済み `crates/sodactl/tests/agent_integrations_cli.rs` に対して `cargo test --release --locked -p sodactl --test agent_integrations_cli` を実行 → exit `101`）:
```text
running 2 tests
test status_table_and_json ... FAILED
test malformed_status_is_not_a_result ... ok

failures:

---- status_table_and_json stdout ----

thread 'status_table_and_json' (959) panicked at crates/sodactl/tests/agent_integrations_cli.rs:91:5:
assertion `left == right` failed
  left: "kind\t実行ファイル\tフック\nclaude\tあり\t導入済み\ncodex\tなし\t更新が必要\ncopilot\t不明\t未導入\nagy\tあり\t導入済み\nmuse\t不明\t未導入\n"
 right: "kind\t実行ファイル\tフック\nclaude\tあり\t導入済み\ncodex\tなし\t更新が必要\ncopilot\t不明\t未導入\nagy\tあり\t導入済み\nmuse\t不明\t未導入\ngrok\tあり\t導入済み\ncursor\tなし\t未導入\n"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

failures:
    status_table_and_json

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
```
- 復元確認: `crates/sodactl/src/agent_integrations.rs`（SHA `0a841494e9123786e059d67be38f41a0d4a2e02da2d97978128b63421702f744`、mode `0o644`）および正例バイナリー `target/release/sodactl`（SHA `24f2a31a3b873f2fcc7f88c12be7ac6eaa13103238bfadec4de97b36f5c3a375`）が仮戻し前と完全一致することを確認し、復元後に `python3 scripts/smoke_sodactl_command_contract.py` exit 0 を再確認。
- sandbox user namespace 上で `plugin_managed` の所有者検査 3 試験が `ConfigurationUnsafe` で失敗したため、`AGENTS.md` 規定に従い実 UID 環境で再実行し 209/209 PASS を確認。

## 起動確認（smoke）
`./scripts/aidev smoke`（7 本すべて pass、exit 0、所要 25s）:
```text
smoke: 20261211-native-sodactl-command-contract
$ python3 scripts/migration-progress.py --check
OK: 受入重み 56.21/67 (83.9%）、完全受入 46/67 (68.7%)。行内訳: 完全 46、部分 19、未受入 2。段階: 受入済み 147/225 件（件数は参考値。重み率の分母は行数）
$ node scripts/smoke_web_design_parity.mjs
ok embedded web design parity smoke (20 assets, 5x404, login, PTY x2, screens, settings, reload, mobile, pageErrors=0, legacy=0)
$ python3 scripts/smoke_workspace_organization.py
ok workspace organization smoke (CLI CRUD/reorder/collapse/delete/auth=3, TUI Ctrl+B U/Esc/PTY return, restart persistence)
$ python3 scripts/smoke_additional_agents.py
ok additional agents smoke (WS unauth=401, agent_sessions/conversation stale-run, sodactl agent usage, Codex quota+cache+cost, statusline-run)
$ python3 scripts/smoke_state_schema_boundary.py
ok state schema boundary smoke (session v2/unknown/corrupt fail-closed+preserved, auth v2 fail-closed+preserved, v1 recovery UUID intact)
$ python3 scripts/smoke_sodactl_command_contract.py
ok sodactl command contract smoke (exit 2 input/non-loopback, exit 3 auth/logout-revocation, exit 0 single-line JSON across login/session/8 mgmt/logout/debug)
$ SODA_TEST_FIXED_BIN_DIR="${SODA_TEST_FIXED_BIN_DIR:-$PWD/target/release}" ./scripts/smoke --graph-cli
ok graph CLI controls, server revisions, stopped pane, JSON reads, and real PTY input
smoke: pass (exit 0, 7 本)
```

## 未検証の穴（skip / 環境不足）
- Windows / macOS 実機での CLI 起動・認証・終了（`T9.01.windows` / `T9.01.macos` は別段階の残差として未受入を維持）。
- 実 OpenSSH 遠隔機器の残る補助・管理コマンド（`T9.04.remote` は別段階）。
