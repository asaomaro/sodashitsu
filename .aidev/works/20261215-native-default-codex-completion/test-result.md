# 検証記録: 既定の共有デーモン構成でCodexの完了を受け取る（T8.17.default-codex）

- 対象 HEAD（T1+T2 実装時点）: `c03d9ab8da559d5787e0fdec0ee3ebc7ab246b1b`
- 対象バイナリ:
  - `target/release/soda` SHA-256: `46da7d77bf24c6388262fcaa423c1575cb8c2d050918439e8e4a25e6e5a1431c`
  - 実 Codex CLI: `/home/asaomaro/.local/bin/codex`（`codex-cli 0.177.3`）

## 1. 静的検査・単体試験・ビルド（T1）
- `rustfmt --edition 2024 --check crates/pty/src/linux/observation.rs crates/server/src/runtime/pane_invocation.rs crates/server/src/runtime/panes/mod.rs crates/server/src/runtime/panes/hub.rs` → exit 0
- `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-pty --all-features --lib completion` → exit 0（1 passed: `linux::observation::completion_reporter_rejects_non_sodactl_peer_without_probe`）
- `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda` → exit 0

## 2. 実 `codex-cli 0.177.3`（既定起動・`--no-daemon` なし）E2E スモーク（T2）
- `python3 -m py_compile scripts/smoke_default_codex_completion.py` → exit 0
- `timeout -k 5 180 /usr/bin/python3 scripts/smoke_default_codex_completion.py` → exit 0（~9s）
  - 出力: `{"ok": true, "codex_version": "codex-cli 0.177.3", "spoofed_hook_rejected": true, "default_codex_turn1_completed": true, "stop_hook_active_cancelled": true, "default_codex_turn2_and_pty_retire": true, "run1_run2_isolated": true}`
  - 検証内容:
    1. 負対照 1: 非 `codex` 親（ペイン内通常シェル）からの `sodactl agent report-hook --engine codex` 偽 `Stop` 報告で完了通知が捏造されない（`{"notice": None}`）
    2. 正常系 Turn 1: 実 `codex-cli 0.177.3`（`--no-daemon` なし、隔離 `CODEX_HOME`＋loopback モック Responses endpoint）で `SessionStart` → `UserPromptSubmit` → `Stop (stop_hook_active=False)` により対象 `(workspace_id, pane_id, run1)` へ `kind: "completed"`（整数 `occurred_at` 付き）が配信される
    3. 負対照 2: 同一 `(session_id, turn_id)` に対する `stop_hook_active: true` で既存完了が取り消され新規完了が捏造されない（`{"notice": None}`）
    4. 正常系 Turn 2＋実 PTY 入力失効: 2 ターン目で別 `notice_id` の `kind: "completed"` を受信後、実 PTY 入力で `{"notice": None}` へ失効する
    5. ペイン停止／再起動（`POST /stop` + `/start`）で `run2 != run1` かつ `run2` の `notification_current` が `{"notice": None}`（`run1` 完了が漏れない）

## 3. 進捗台帳整合・標準スモーク（T3）
- `python3 scripts/migration-progress.py --check --previous <base-main-d7790da1>` → exit 0
  - `OK: 受入重み 62.63/67 (93.5%）、完全受入 49/67 (73.1%)。行内訳: 完全 49、部分 18、未受入 0。段階: 受入済み 195/225 件（件数は参考値。重み率の分母は行数）`
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` → exit 0（17/17 PASS, 4m37s）
