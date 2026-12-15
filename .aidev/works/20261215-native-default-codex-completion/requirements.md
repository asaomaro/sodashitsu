# 要件定義: 既定の共有デーモン構成でCodexの完了を受け取る（T8.17.default-codex）

## 目的
`T8.17`（会話の要約セッションと通知配信）の残りマイルストーン `T8.17.default-codex`（「既定の共有デーモン構成でCodexの完了を受け取る」）について、`--no-daemon` を付けない既定起動の Codex（直接 TTY 親および TTY なしの共有デーモン親の双方）から届く `SessionStart` / `UserPromptSubmit` / `Stop` フックを、同じ run と報告元の一致・画面待機証明・なりすまし拒否を維持したまま `kind: "completed"` 通知として受理・配信し、実 `codex` バイナリ（`codex-cli 0.177.3`、loopback モック endpoint・隔離 `CODEX_HOME`）で E2E 検証して受入する。

## 対象範囲
- マイルストーン: `T8.17.default-codex`（`docs/migration/progress.json`、重み `1/9`）
- 対象コード:
  - `crates/pty/src/linux/observation.rs`（`completion_reporter` の `--no-daemon` 限定解除および共有デーモン親＋ペイン前景 `codex` 照合）
  - `crates/server/src/runtime/pane_invocation.rs`（`ReportOrigin::capture_completion` へ対象ペインの `ObservationProbe` を渡す）
  - `crates/server/src/runtime/panes/{mod.rs,hub.rs}`（`invocation_probe` 非同期・非ブロッキング取得）
- 検証:
  - Rust 単体試験（`sodashitsu-pty` / `sodashitsu-server`）
  - 実 `codex` バイナリ（`--no-daemon` なし・既定起動）＋隔離 `soda serve`＋loopback モック Responses endpoint での E2E スモーク（`scripts/smoke_default_codex_completion.py`）
- 非対象:
  - 追加の通知配信（`T8.17.additional-delivery`）は別 work

## 受入基準
- [ ] AC1: 既定起動 Codex（直接 TTY 親・共有デーモン親）の完了報告元証明と厳格な境界維持 —
  1. `crates/pty/src/linux/observation.rs` の `completion_reporter` が、sibling `sodactl agent report-hook --engine codex`（`tty == 0`）から `/bin/sh|/bin/bash|/bin/dash`（最大 2 段）を辿った先で `names.executable == Some("codex")` を検証する際、① `parent.stat.tty != 0` であれば `--no-daemon` 引数なしでも直接の報告元として受理し、② `parent.stat.tty == 0`（共有デーモン親）であればチェーン全体と実行ファイルピンを検証した上で対象ペイン自身の `ObservationProbe::sample` から一意の前景 `codex` プロセスをピン留めして報告元とすること。
  2. なりすましフック（非 `codex` 親、別引数、前景が `codex` でないペイン）、`stop_hook_active: true` / `Continued`、不一致 `(session_id, turn_id)` は引き続き拒否すること。
- [ ] AC2: 実 `codex` バイナリ既定起動での E2E 検証 — `scripts/smoke_default_codex_completion.py` により、隔離 `CODEX_HOME` と loopback モック Responses endpoint 上で実 `codex` を `--no-daemon` なしで起動し、① `SessionStart` → `UserPromptSubmit` → `Stop` で対象 `(workspace_id, pane_id, run_id)` にちょうど 1 件の `kind: "completed"`（`occurred_at` 付き）が `notification_live_changed` / `notification_current` へ配信されること、② 負対照として非 `codex` プロセスからの直接 `sodactl agent report-hook --engine codex` なりすまし報告および `stop_hook_active: true`（継続）で完了が捏造されないこと、③ 対象ペインへの実 PTY 入力で元の完了通知が失効し `notification_current` が `None` になること、④ ペイン再起動後の `run1`/`run2` 隔離を確認すること。
- [ ] AC3: 台帳・回帰・独立レビュー — `T8.17.default-codex` を `accepted` に同期し（`T8.17.additional-delivery` が残るため `T8.17` の `legacyStatus` は `部分受入` を維持）、`migration-progress.py --check --previous`、`aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`aidev verify --strict` を通す。
