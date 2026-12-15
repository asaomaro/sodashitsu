# 独立最終レビュー: 既定の共有デーモン構成でCodexの完了を受け取る（T8.17.default-codex）

## R1（fresh Independent Final Reviewer `3f8e1dcd-62d5-4d38-b4f0-293623cc669a`）
- **AC1**:
  - `crates/pty/src/linux/observation.rs::completion_reporter` の `--no-daemon` 限定解除（`tty != 0` 直接親）および `tty == 0` 共有デーモン親の `chain` 再検査・`probe == None -> Err(E::Changed)`・`probe.sample(deadline)` による一意前景 `codex` ピン留め・`executable_pins` 寿命維持を確認。
  - `crates/server/src/runtime/panes/{mod.rs,hub.rs}` の `Job::InvocationProbe` が `self.queue_invocation` と `self.invocation_slot(authenticated.request())` を経由してケイパビリティ認証し、`pane_invocation.rs` が `is_turn`・`else`（`SessionStart`）の双方へ `codex_probe` を渡していることを確認。
- **AC2**: `scripts/smoke_default_codex_completion.py` による実 `codex-cli 0.177.3`（`--no-daemon` なし、loopback モック endpoint）のなりすまし拒否・Turn 1 完了（`occurred_at` 整数）・`stop_hook_active: true` 取消・Turn 2 別 `notice_id` 完了＋実 PTY 入力失効・ペイン停止／再起動 `run1`/`run2` 隔離を確認。
- **AC3**: `docs/migration/progress.json` / `progress.md`（`62.63/67 = 93.5%`, `195/225`）および親 `tasks.md` の整合、Linux `#[cfg]` ゲート、旧互換コード非混入を確認。
- **NIT（2件、差し戻し不要）**: `smoke_default_codex_completion.py` の `notification_live_changed` プッシュ明示照合（既存完了・遠隔完了スモークで網羅）、親 `tasks.md` 末尾の旧履歴記述（先頭追記で最新状態を明示済み）。
- **判定**: `FINDINGS: 0`（PASS）
