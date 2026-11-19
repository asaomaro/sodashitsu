# 構造設計 — 現在のClaude Code・Codexペインの利用状況

## 依存と担当

| 部分 | 担当 |
| --- | --- |
| `crates/protocol/src/agent_usage.rs` | 現在の3つのIDと値のwire応答、8KiBとJSONの整数範囲。既存のEngineに揃える |
| `crates/agent-usage/src/{lib,claude,codex}.rs` | 有限の記録から数値だけを得る純粋な解析。ファイルの場所、資格、状態保存を持たない |
| `crates/agent-usage/src/source/` と `crates/persist/src/file.rs` | 起動時の根を使う記録検索と同一FDの区間読取り。一般のファイル閲覧から新しいパスを受け取らない |
| `runtime/agent_usage.rs` | Hubの現行報告を確認し、同時枠、絶対期限、切断・失効・停止、作業の回収と最終採用を所有する |
| `runtime/http/agents.rs` | 通常ログイン専用の受付、strict JSON、エラーとno-store。ブリッジにはこの読み取りを公開しない |

## 呼び出し経路

HTTP → 通常CallerとHubのBindingScope → 利用状況の所有者 → 検証済みのクライアント記録と有限の解析 → 親会話・run・資格の再確認 → 応答。プログラムの本文、ログパス、会話IDは最後に返す構造へ渡さない。unreportedを早期に返す場合も、その世代と資格を確認する。

1要求の物理記録は読み取り専用。ファイルIOはHubとSourceのロック外で行い、状態変化の検査だけを既存の現行スコープで行う。読み取りに失敗した場合に別の未検証パスへ落ちる経路を設けない。解析は有限のバイトと型から結果を作り、未使用時のタイマーや永続キャッシュを持たない。

既存の実Caller・run・親報告と同一FD読取りのアンカーは [調査](research.md) に記載した。配布用の確認は同じバイナリと専用HOMEから行う。
