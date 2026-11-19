# 調査 — Claude Code・Codex のペイン利用状況

## 数値の出所

- Node版の `packages/server/src/usage/claudeScan.ts` は、会話記録のassistant行の `message.usage` から入力、出力、キャッシュ読取り、キャッシュ作成を読む。同じ応答IDを重複集計せず、syntheticモデルを除外し、主会話とサブエージェントの記録を分ける。Claude APIも、キャッシュされた入力と通常入力が別欄であることを説明している。最初の対象は会話ファイルに記録された範囲で、請求額、記録に無い見積り、未文書の会計イベントは扱わない。[Claude APIのキャッシュとトークン](https://platform.claude.com/docs/en/build-with-claude/prompt-caching)
- Node版の `packages/server/src/usage/codexRollout.ts` は、`event_msg.payload.type == "token_count"` の `info.total_token_usage` を累計として保持し、`last_token_usage` と `model_context_window` から現在のコンテキスト値を読む。モデルは `turn_context.payload.model`。Codex本体はこの構造のTokenCountを送り、現在の値には文脈を再計算した値が入る経路もある。コンテキスト率は記録にある直近のtotalとwindowから見た比で、課金やクライアント独自の残量率とは独立する。[CodexのTokenCount実装](https://github.com/openai/codex/blob/main/codex-rs/core/src/session/mod.rs) [Codexの値の定義](https://github.com/openai/codex/blob/main/codex-rs/app-server-protocol/src/protocol/v2/thread.rs)

## 記録ファイルと権限

- `packages/server/src/usage/claudeSource.ts` は `~/.claude/projects/<project>/<session>.jsonl` とサーバーの `CLAUDE_CONFIG_DIR` を使い、子は主記録の隣の `<session>/subagents/agent-*.jsonl` にある。参照候補はサーバーの親会話報告から絞れる。Rustのフック報告はパスを保存しないので、新しいAPIでも外部が渡すパスは不要。
- `packages/server/src/agent/codexSession.ts` の記録は `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-<日時>-<id>.jsonl`。先頭に `session_meta.payload.id` があり、記録の実IDを照合できる。Node版も照合を行う経路を持つ。サーバーの固定環境と認証済みの会話IDだけで検索できる。
- Rust版の `crates/server/src/runtime/panes/work_binding.rs` の `BindingScope::check_report` は実Caller、Sourceの構成世代、ペインのrun、親会話の世代を再確認する。作業先への永続固定が無くてもHubから現行の報告を取得できる。ファイル読取り中はHubを占有せず、結果を採用する直前に同じ発行済みscopeを検査する。
- `crates/persist/src/file.rs` は親FDと通常ファイルを検証し、`BoundedFile` は同じFDの読取り前後のメタデータを検証できる。任意のログ全体を確保する方法にはせず、同じFDから有限の前半または末尾を読む手段を加える。runを閉じるとusageのI/O枠も解放し、古い結果へ変えない。

## 実装アンカー

`crates/protocol/src/agent_report.rs` のEngineと親会話の値、`runtime/http/agents.rs` の通常Cookieの認証、`runtime/panes/{mod,work_binding}.rs` の現行報告、`crates/persist/src/file/{directory}.rs` の物理指定、検証用の `scripts/smoke_pane_invocation.py` と実際のフックに渡す専用HOMEを再利用する。Node版のソースと供給側の型を照合した。実際のアカウントの記録は読み取っていない。
