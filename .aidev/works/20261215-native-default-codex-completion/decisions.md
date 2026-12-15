# 判断記録: 既定の共有デーモン構成でCodexの完了を受け取る（T8.17.default-codex）

## D1. 既定 Codex の直接 TTY 親・共有デーモン親の双方の証明設計
- **決定**: `crates/pty/src/linux/observation.rs` の `completion_reporter` から `args.get(1) != Some(b"--no-daemon")` 制限を外し、① `parent.stat.tty != 0 && names.executable == Some("codex")` の直接親、② `parent.stat.tty == 0 && names.executable == Some("codex")` の共有デーモン親（`probe.sample(deadline)` で対象ペインの一意な前景 `codex` プロセスをピン留め）の双方を受理する。
- **理由**: 実機導入済みの `codex-cli 0.177.3` を `--no-daemon` なしで起動した際、フック親は `tty != 0` の `codex` 本体となる一方、共有デーモン構成では `tty == 0` の `codex` デーモンが親となる。いずれの場合も `hub.rs` 側の `invocation_slot` ケイパビリティ認証・`origin.is_foreground(&probe)`・`origin.same_process(start)`・`CompletionCandidate`・`CompletionScope` の画面待機証明を一切緩めずに同一の前景 `codex` プロセスへ束縛できる。

## D2. `Job::InvocationProbe` のケイパビリティ認証と非ブロッキング取得
- **決定**: 既存の `Job::CursorTicket` / `Panes::cursor_ticket` パターンに合わせ、`self.queue_invocation(authenticated, Job::InvocationProbe)` と `self.invocation_slot(authenticated.request())` を経由して `ObservationProbe` を取得する。
- **理由**: `pane_invocation::Request` を `Clone` せずに済み、`invocation_jobs` セマフォ・サーバー稼働状態・期限・`request.capability` 認証をすべて通った正規ピアだけに `/proc` サンプリングを許可できるため。
