# 検証記録: 他の対象エンジンと別機器での分岐（T8.18.other-forks）

- 対象 HEAD（T1+T2 実装時点）: `8e2723add332a1347f31a7a69ed652f417540abe`
- 対象バイナリ:
  - `target/release/soda` SHA-256: `6591bbc418b1df6beac6f34311ba10fbd807be5a7f7163d11c01c25fd117ab04`

## 1. 静的検査・単体試験・Web ビルド・`soda` ビルド（T1）
- `rustfmt --edition 2024 --check`（変更 10 `.rs` ファイル）→ exit 0
- `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib agent_fork` → exit 0（17 passed; 0 failed）
- `cd web && npm run build`（`vue-tsc --noEmit && vite build && node scripts/build-display.mjs`）→ exit 0
- `cd web && env -u DISPLAY -u WAYLAND_DISPLAY npx vitest run candidate/agent-fork-menu.test.ts candidate/native-fork.test.ts tests/client.test.ts -t "fork|Muse|Copilot"` → exit 0（3 files, 13 passed）
- `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda` → exit 0

## 2. 実 PTY＋実 OpenSSH A↔B＋実 Chromium 採用版 Vue E2E スモーク（T2）
- `python3 -m py_compile scripts/smoke_other_forks.py` → exit 0
- `env -u DISPLAY -u WAYLAND_DISPLAY timeout -k 5 240 /usr/bin/python3 scripts/smoke_other_forks.py` → exit 0（42s）
  - 出力: `{"ok": true, "unauth_401": true, "remote_usage_rejected": true, "local_copilot": {"engine": "copilot", "same_status": "ready", "worktree_status": "ready", "worktree_notice": "sent", "worktree_path": "/tmp/soda-other-forks-lm1zrht8/A/worktrees/repo-copilot/smoke-copilot-wt"}, "local_muse": {"engine": "muse", "same_status": "ready", "worktree_status": "ready", "worktree_notice": "sent", "worktree_path": "/tmp/soda-other-forks-lm1zrht8/A/worktrees/repo-muse/smoke-muse-wt"}, "remote_vue_fork": {"remoteForkReady": true, "stageText": "エージェントの手が空きました。", "pageErrors": []}, "remote_panes_before_after": [1, 2]}`
  - 検証内容:
    1. ローカル Copilot（実 ELF バイナリ＋Content-Length JSON-RPC＋実 PTY＋実 Git リポジトリ）の同一ディレクトリ分岐（`ready`）および worktree＋`first_notice: true` 分岐（`ready`・`notice == sent`・子 PTY での本文受信ログ確認）
    2. ローカル Muse（実 ELF バイナリ＋NDJSON JSON-RPC＋実 PTY＋実 Git リポジトリ）の同一ディレクトリ分岐（`ready`）および worktree＋`first_notice: true` 分岐（`ready`・`notice == sent`・子 PTY での本文受信ログ確認）
    3. 未認証 HTTP `GET /api/v1/state` → 401、SSH ブリッジ上の `agent_usage_accounts` 拒否（`authentication_required`）
    4. 実 OpenSSH A↔B 接続下で、B 上の稼働 Copilot ペインを A の実 Chromium 採用版 Vue から選択 → マシン切替 → ペインヘッダの fork ボタンから `AgentForkDialog` を開き、`agent_fork_preview`（`available`）→ 分岐確定 → `[data-fork-stage="ready"]`（「エージェントの手が空きました。」）到達・B 側ペイン数 `1 → 2`・`pageErrors == []`

## 3. 進捗台帳整合・標準スモーク（T3）
- `git show 785ab174:docs/migration/progress.json > /tmp/prev-t818of.json && python3 scripts/migration-progress.py --check --previous /tmp/prev-t818of.json` → exit 0（`OK: 受入重み 62.92/67 (93.9%）、完全受入 51/67 (76.1%)。行内訳: 完全 51、部分 16、未受入 0。段階: 受入済み 198/225 件`）
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` → exit 0（17/17 PASS、4m43s、R1 修正前の候補 `8e2723ad`）

## 4. 独立最終レビュー R1 指摘の修正後の再検証
- 修正: `ConnectionGrant::is_terminal_authorized_for`（`lifecycle.rs`）を追加し `State::create_fork_child`（`fork_child.rs`）で `publish_with_attachment` と併用（SHOULD-1）。`smoke_other_forks.py` の最初の知らせ照合を親セッションのログを除いた子だけに限定（NIT-2）。
- `rustfmt --edition 2024 --check crates/server/src/runtime/lifecycle.rs crates/server/src/runtime/panes/fork_child.rs` → exit 0
- `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda` → exit 0（`target/release/soda` SHA-256: `93f99eb3da678c60d0b35d9f46124075be9d6f978dd2a7ac31256e78f69a40a3`）
- `env -u DISPLAY -u WAYLAND_DISPLAY timeout -k 5 240 /usr/bin/python3 scripts/smoke_other_forks.py` → exit 0（全項目同一結果: Copilot/Muse 同一・worktree `ready`＋`notice sent`、401、リモート usage 拒否、Vue 別機器 fork `ready`、B ペイン `1→2`、`pageErrors: []`）
- 影響範囲: 修正は fork の子ペイン生成境界のみで、他経路の `aidev smoke` は再実行しない（AGENTS.md の検証範囲方針）。
