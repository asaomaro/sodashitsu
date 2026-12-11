# テスト結果: 通常更新時の状態スキーマ境界の正式受入（T11.03.future-schema）

## 実行したもの
- `umask 077 && cargo test --release --locked -p sodashitsu-domain --all-features` — 162 passed (107 unit + 10 + 6 + 3 + 18 + 10 + 8 integration) / 0 failed / 0 skipped
- `umask 077 && cargo test --release --locked -p sodashitsu-persist --all-features -- --test-threads=1`（所有者検査の user namespace UID 変化を回避する `AGENTS.md` 規定に従い実 UID 環境で実行） — 77 passed (38 unit + 5 artifacts + 9 atomic + 9 files + 2 lock_process + 9 locks + 3 project_atomic + 2 doctests) / 0 failed / 0 skipped
- 固定 release バイナリー（`soda` SHA `adda83c3d5e0f68db9d706556998c6ccc638b3731bbeb88bf44257fb16a6e267`、`sodactl` SHA `da527df027c93614750f146e8b8a4edaabf4dc8eba480438212e1abe894683ad`）による `python3 scripts/smoke_state_schema_boundary.py` — exit 0
  - `ok state schema boundary smoke (session v2/unknown/corrupt fail-closed+preserved, auth v2 fail-closed+preserved, v1 recovery UUID intact)`

## 受け入れ基準ごとの判定
- AC1: pass — `sodashitsu-domain`（162 passed）および `sodashitsu-persist --all-features`（77 passed）の全試験が `--release --locked` で 0 failed。
- AC2: pass — `scripts/smoke_state_schema_boundary.py` で `session.json` の将来 `schema_version: 2`・未知フィールド・破損 JSON いずれも `soda serve` が非 0 で fail-closed 拒否し、元バイト列と `0600` 権限が無変更保全されることを確認。
- AC3: pass — `scripts/smoke_state_schema_boundary.py` で `auth.json` の将来 `schema_version: 2` に対し `soda serve` が非 0 で fail-closed 拒否し、元バイト列と `0600` 権限が無変更保全されることを確認。
- AC4: pass — 正常な `schema_version: 1` の `session.json`・`auth.json` を復元した再起動で `soda serve` が正常起動し、既存認証トークンでの再ログインおよび `sodactl workspace list` / `sodactl state` により既存ワークスペース・ペイン UUID が再採番されず保持されていることを確認。
- AC5: pass — `.aidev/config.yml` へ `python3 scripts/smoke_state_schema_boundary.py` を登録し、`./scripts/aidev smoke`（6/6 本、下記参照）および `python3 scripts/migration-progress.py --check --previous` を通過。

## 失敗の証跡
なし（初回 sandbox 内での `sodashitsu-persist` 実行時、user namespace の UID 変化により `final_directory_open_observes_symlink_retarget_before_open` のみ失敗したため、`AGENTS.md` の所有者検査テスト規定に従い実 UID 環境で再実行し 77/77 PASS を確認）。

## 起動確認（smoke）
`./scripts/aidev smoke`（6 本すべて pass、exit 0、所要 25s）:
```text
smoke: 20261211-20261211-native-state-schema-boundary
$ python3 scripts/migration-progress.py --check
OK: 受入重み 56.04/67 (83.6%）、完全受入 46/67 (68.7%)。行内訳: 完全 46、部分 19、未受入 2。段階: 受入済み 146/225 件（件数は参考値。重み率の分母は行数）
$ node scripts/smoke_web_design_parity.mjs
ok embedded web design parity smoke (20 assets, 5x404, login, PTY x2, screens, settings, reload, mobile, pageErrors=0, legacy=0)
$ python3 scripts/smoke_workspace_organization.py
ok workspace organization smoke (CLI CRUD/reorder/collapse/delete/auth=3, TUI Ctrl+B U/Esc/PTY return, restart persistence)
$ python3 scripts/smoke_additional_agents.py
ok additional agents smoke (WS unauth=401, agent_sessions/conversation stale-run, sodactl agent usage, Codex quota+cache+cost, statusline-run)
$ python3 scripts/smoke_state_schema_boundary.py
ok state schema boundary smoke (session v2/unknown/corrupt fail-closed+preserved, auth v2 fail-closed+preserved, v1 recovery UUID intact)
$ SODA_TEST_FIXED_BIN_DIR="${SODA_TEST_FIXED_BIN_DIR:-$PWD/target/release}" ./scripts/smoke --graph-cli
ok graph CLI controls, server revisions, stopped pane, JSON reads, and real PTY input
smoke: pass (exit 0, 6 本)
```

## 未検証の穴（skip / 環境不足）
- Node 版旧保存形式からの自動変換・救済は `AGENTS.md` 方針により非対象。
- Linux ネイティブ実機全配布・WSL 全配布・Windows/macOS 実機は別段階（`T11.03.linux-native` / `T11.03.wsl-full` / `T11.03.windows` / `T11.03.macos`）の残差として未受入のまま維持。
