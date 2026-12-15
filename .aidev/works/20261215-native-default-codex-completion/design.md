# 仕様設計: 既定の共有デーモン構成でCodexの完了を受け取る（T8.17.default-codex）

## 1. `crates/pty/src/linux/observation.rs` の変更
- `completion_reporter` のシグネチャを `pub fn completion_reporter(peer: u32, probe: Option<&ObservationProbe>, deadline: Instant) -> Result<(ProcessObservation, std::os::fd::OwnedFd)>` へ拡張する。
- フック側検証（既存と同一の前提）:
  - `first`（`peer`）は sibling `sodactl`、引数は `completion_report_arguments(&args)` に厳密一致、`first.stat.tty == 0`。
  - `executable_pins` と `chain` を保持し、最大 3 回親を辿る（途中は `/bin/sh|/bin/bash|/bin/dash` かつ同一 `session`/`pgrp` のみ許可）。
- 親の判定:
  1. `parent.stat.tty != 0`:
     - `names.executable.as_deref() == Some("codex")` のみ要求する（旧 `args.get(1) != Some(b"--no-daemon")` 制限を撤去）。
     - `parent` を `pin_process(deadline)` し、`chain` 全要素の `check(&mut budget)`・`chain[0]` の `sodactl` 一致・中間シェルのホワイトリスト一致を再確認してから `executable_pins` を解放し、`(observed, pinned)` を返す。
  2. `parent.stat.tty == 0`:
     - `parent` が中間シェル（`/bin/sh|/bin/bash|/bin/dash` かつ同一 `session`/`pgrp`）なら従来通り上へ辿る。
     - それ以外で `parent.names(&mut budget)?.executable.as_deref() == Some("codex")` の場合（共有デーモン親）:
       - `chain.push(parent.clone())` して `chain` 全要素の `check(&mut budget)`・`chain[0]` の `sodactl` 一致・中間シェル一致を検証する。
       - 渡された `probe` が `None` の場合は `Err(E::Changed)` を返す。
       - `Some(probe)` のときは `probe.sample(deadline)?` を取得し、`sample.into_processes()` から `p.names.executable.as_deref() == Some("codex")` かつ `p.process.stat.tty != 0` を満たす前景プロセスを抽出する。
       - ちょうど 1 件の前景 `codex` プロセスが見つかった場合のみ `observed.pin_process(deadline)?` を取得し、`chain` 全要素の最終 `check(&mut budget)` 通過後に `executable_pins` を解放して `(observed, pinned)` を返す。0 件または複数件なら `Err(E::Changed)` を返す。
     - それ以外の `tty == 0` 親（非シェル・非 `codex`）は `Err(E::Changed)` で拒否する。

## 2. `crates/server/src/runtime/` の変更
1. `crates/server/src/runtime/panes/hub.rs` & `mod.rs`:
   - 既存の `Job::CursorTicket` / `Panes::cursor_ticket` パターンに倣い、`Job::InvocationProbe(Authenticated, oneshot::Sender<Result<(Authenticated, Option<ObservationProbe>), Failure>>, OwnedSemaphorePermit)` と `Panes::invocation_probe(&self, authenticated: Authenticated) -> Result<(Authenticated, Option<ObservationProbe>), Failure>`（`self.queue_invocation` 経由で `invocation_jobs` permit / `clients.status()` / `authenticated.expired()` を自動適用）を追加する。
   - `hub.rs` 側では必ず `self.invocation_slot(authenticated.request())` を通して `target.pane_id` / `target.run_id` / `request.capability` を認証・検証した上で、`slot.handle.as_ref().map(|h| h.directory_probe())` を `(authenticated, probe)` として返す（`Request` の clone 不要、未認証ピアによる `/proc` サンプリング防止、ブロッキング I/O なし）。
2. `crates/server/src/runtime/pane_invocation.rs`:
   - `engine == Some(AgentKind::Codex)` のとき 1 度だけ `shared.panes.invocation_probe(authenticated).await` を呼び出して `(authenticated, codex_probe)` を取得する（失敗時は `Reply::Rejected(error)` を返して終了）。
   - `codex_probe: Option<ObservationProbe>` を `is_turn` 側（`CodexTurn`、`L530`）と `else` 側（`SessionStart`、`L558`）の**両方の** `bounded_turn_proof` クロージャへ `move` し、`ReportOrigin::capture_completion(peer, codex_probe.as_ref(), limit)` を呼び出す。これにより共有デーモン構成でも `SessionStart`（`slot.completion_start`）と `CodexTurn`（`proof`）の両方が同一の前景 `codex` プロセスへピン留めされる。
   - `hub.rs` の `slot.completion_start`、`origin.is_foreground(&probe)`、`origin.same_process(start)`、`CompletionCandidate::accepted`、`CompletionScope::new` の検証ロジックは一切緩めずそのまま使用する。

## 3. 単体試験・E2E 検証設計
- 単体試験:
  - `crates/pty/src/linux/observation.rs`: `completion_report_arguments` の既存試験維持＋非 `sodactl` ピア／`probe == None` 拒否テスト。
  - `crates/server`: `cargo test --release --locked -p sodashitsu-server --lib notification` の回帰確認。
- E2E スモーク（`scripts/smoke_default_codex_completion.py`）:
  - 実 `/home/asaomaro/.local/bin/codex`（または PATH 上の `codex`、`codex-cli 0.177.3`）を `--no-daemon` なしで起動。
  - 隔離 `CODEX_HOME`（`config.toml` に loopback モック Responses endpoint + `codex_hooks = true` + `trust_level = "trusted"`、`hooks.json` に `SessionStart`/`UserPromptSubmit`/`Stop` で `sodactl agent report-hook --engine codex`）を構成。
  - 初回フック信頼プロンプト（`Review hooks`）が出た場合は自動で `2` + Enter を送信し、以下をすべて必須ステップとして検証する:
    1. 負対照 1: ペイン外の非 `codex` プロセスから `sodactl agent report-hook --engine codex` で偽 `Stop` を送信しても完了通知が生成されないこと
    2. 正常系: 実 `codex` 既定起動の 1 ターン完了で対象 `(workspace_id, pane_id, run_id)` にちょうど 1 件の `kind: "completed"`（`occurred_at` 整数付き）が `notification_live_changed` / `notification_current` へ届くこと
    3. 負対照 2: 同一ターンに対する `stop_hook_active: true`（継続）で既存完了が取り消され新規完了が捏造されないこと
    4. 実 PTY 入力失効: 次の 1 ターン完了で再度 `kind: "completed"` を受信したのち、対象ペインへ実 PTY 入力すると完了通知が失効し `notification_current == {"notice": None}` になること
    5. ペイン停止／再起動で `run1 != run2` かつ旧 `run1` 完了が `run2` へ漏れないこと
