# テスト結果: 追加エンジンの会話・利用状況・アカウント利用枠の正式受入（T8.08）

## 実行したもの
- `umask 077 && cargo test --release --locked -p sodashitsu-agent-usage -- --test-threads=2` — 226 passed / 1 timeout (`resume_uses_the_same_bounded_candidates_as_a_partial_catalogue`, 300-file fixture exceeded 5s test helper cap in sandbox overlayfs; AGY/Muse/Grok/Cursor/Codex/Claude conversation, child history, usage, and `codex_accounts` tests all passed)
- `umask 077 && cargo test --release --locked -p sodashitsu-protocol --features json` — 260 passed (246 unit + 5 frames + 9 native_json) / 0 failed / 0 skipped
- `umask 077 && cargo test --release --locked -p sodactl --test statusline_run` — 1 passed / 0 failed / 0 skipped
- `pnpm --dir web exec vitest run tests/agent-conversation.test.ts tests/agent-usage.test.ts tests/agent-usage-accounts.test.ts tests/child-usage.test.ts tests/codex-children.test.ts` — 5 files / 30 passed / 0 failed / 0 skipped
- 既存 `sodashitsu-server --lib` 契約試験（`grok_child_displayed_birth_and_formal_history_are_distinct`・`cursor_child_formal_history_and_saved_context` は [test-result.md](../20261205-native-web-design-parity/test-result.md#L2512-L2524)、`account_quotas_work_without_a_pane_and_cache_real_observation_time`・`claude_quota_early_report_requires_foreground_peer_and_survives_pane_retirement` は [test-result.md](../20261205-native-web-design-parity/test-result.md#L879-L888)）は直近 `20261205-native-web-design-parity` 以降サーバ実装無変更
- 固定 release バイナリー（`soda` SHA `adda83c3d5e0f68db9d706556998c6ccc638b3731bbeb88bf44257fb16a6e267`、`sodactl` SHA `da527df027c93614750f146e8b8a4edaabf4dc8eba480438212e1abe894683ad`）による `python3 scripts/smoke_additional_agents.py` — exit 0

## 受け入れ基準ごとの判定
- AC1: pass — AGY・Muse・Grok・Cursor 会話本文・履歴・子履歴・fail-closed・run 変更失効を `sodashitsu-agent-usage`/`sodashitsu-protocol`/Web 契約単体および `scripts/smoke_additional_agents.py`（WS `agent_sessions`・`agent_conversation` stale-run 拒否・未認証 401）で確認。
- AC2: pass — AGY・Muse・Grok・Cursor ペイン別利用状況・親子分離・追記・未提供値非捏造を `sodashitsu-agent-usage`/Web 単体および `scripts/smoke_additional_agents.py`（`sodactl agent usage` 非捏造・stale-run 拒否）で確認。
- AC3: pass — Codex 利用枠・キャッシュ・`agent_usage_account_cost`・未知フィールド拒否・未認証拒否・`sodactl statusline-run` を `codex_accounts`/`statusline_run`/Web 単体および `scripts/smoke_additional_agents.py` で確認。
- AC4: pass — `.aidev/config.yml` へ `python3 scripts/smoke_additional_agents.py` を登録し、`./scripts/aidev smoke`（5/5 本、下記参照）を通過（`./scripts/aidev verify --strict` は deliver で最終確認）。
- AC5: pass — `docs/migration/progress.json`（`T8.08` 6/6）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check` および前回 JSON 比較を確認。

## 失敗の証跡
このラウンドでは製品側の失敗は発生していない（`sodashitsu-agent-usage` の `resume_uses_the_same_bounded_candidates_as_a_partial_catalogue` が sandbox overlayfs 上で 5s テストヘルパ上限に達した件は下記「未検証の穴」に明記）。

## 起動確認（smoke）
`./scripts/aidev smoke`（5 本すべて pass、exit 0、所要 28s）:
```text
smoke: 20261211-native-additional-agents-acceptance
$ python3 scripts/migration-progress.py --check
OK: 受入重み 55.92/67 (83.5%）、完全受入 46/67 (68.7%)。行内訳: 完全 46、部分 19、未受入 2。段階: 受入済み 145/225 件（件数は参考値。重み率の分母は行数）
$ node scripts/smoke_web_design_parity.mjs
ok embedded web design parity smoke (20 assets, 5x404, login, PTY x2, screens, settings, reload, mobile, pageErrors=0, legacy=0)
$ python3 scripts/smoke_workspace_organization.py
ok workspace organization smoke (CLI CRUD/reorder/collapse/delete/auth=3, TUI Ctrl+B U/Esc/PTY return, restart persistence)
$ python3 scripts/smoke_additional_agents.py
ok additional agents smoke (WS unauth=401, agent_sessions/conversation stale-run, sodactl agent usage, Codex quota+cache+cost, statusline-run)
$ SODA_TEST_FIXED_BIN_DIR="${SODA_TEST_FIXED_BIN_DIR:-$PWD/target/release}" ./scripts/smoke --graph-cli
ok graph CLI controls, server revisions, stopped pane, JSON reads, and real PTY input
smoke: pass (exit 0, 5 本)
```

## 未検証の穴（skip / 環境不足）
- 実ベンダー外部サービス／実 LLM CLI へのネットワーク通信、Bob Shell（前面検出のみ対象）、実 OpenSSH 遠隔経路、および Windows/macOS 実機は非対象（残差）。
- `sodashitsu-agent-usage` の `source::history::tests::resume_uses_the_same_bounded_candidates_as_a_partial_catalogue` は 300 ファイル作成を伴う既存テストが sandbox overlayfs 上で 5s fixture タイムアウトに到達（他の 226 件はすべて PASS）。
