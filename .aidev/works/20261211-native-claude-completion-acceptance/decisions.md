# 設計・受入判断メモ: Claude Code 完了通知・run 交代境界の正式受入（T8.17.claude-completion）

## D1: `crates/server/src/runtime/panes/hub.rs` の Claude 完了通知結線
- **事象**: 実装調査と実 PTY スモークの負対照において、`crates/server/src/runtime/panes/hub.rs` が (1) Claude `Stop` による `CompletionScope` 作成・ポーリングを `summary_settings.auto_update == true` 限定にしており、(2) 確定後の `slot.notices.begin_completed(...)` 呼び出しが `scope.kind() == Kind::Codex` のみに限定されていたため、Claude Code の `Stop` フックが `kind == "completed"` 通知を発行しない（`inbox=[]`）欠損を確認した。
- **判断**: `CompletionScope` の作成・ポーリングから `auto_update` 限定ゲートを外し（自動要約自体の `if !auto_enabled { return; }` はそのまま維持）、`slot.notices.begin_completed(...)` の対象を `matches!(scope.kind(), Kind::Codex | Kind::Claude)` へ拡張した。また不要となった `invoke()` 内の `let auto_enabled` 束縛を除去し、`hub.rs` のコンパイル警告 0 件と `rustfmt --edition 2024 --config skip_children=true --check` 通過を確認した。

## D2: 実 PTY スモークのジョブ制御と既定設定検証
- **判断**: `sodashitsu_pty` の `ObservationProbe::has_foreground_job` は実 PTY 上で対話シェルから起動された前景ジョブ（`set -m` で別プロセスグループを持つ前景 `claude` プロセス）を検証するため、`scripts/smoke_claude_completion.py` は `#!/bin/bash` + `set -m` で前景 `claude` ジョブを起動する。さらに `agent_summary_settings` を変更しない既定状態（`auto_update: false`）で Claude 完了通知が配信されることを直接確認する。
