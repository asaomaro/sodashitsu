# 点検 · 通常CLIの会話分岐

## タスク点検ログ

- [should] T1初回。Serdeの通常のenumは、サーバー契約の文字列に加え、JSONの外部タグ表現も受理できる。分岐の状態と理由は文字列に限り、異なるJSON形を拒否する。 [conv:-]

- T1再点検。分岐状態と理由の文字列デコーダーを追加し、外部タグと明示的なnullを拒否するテストが通過。独立再点検は指摘0件。

## 独立最終レビュー初回

- [should] 接頭辞を端末だけで判定するため、同じ接頭辞のアプリペインがあると誤って分岐する。「一意な先頭部分」は全ペインで確かめてから、端末と現行runを検証する。根拠は `crates/sodactl/src/agent_fork/flow.rs` の `execute` と `graph_reads/wire.rs` の `terminal`。 [conv:-]
- [should] 子の作成前の明示 `agent_cancelled` を、送信結果不明と区別する。根拠は `crates/sodactl/src/agent_fork/flow.rs` の `start_error` と `crates/server/src/runtime/ws/agent_fork.rs` の `inspect_for_launch`。 [conv:-]

## 修正差分の独立再レビュー

残存指摘0件。全ペインの接頭辞の一意性を先に判定し、端末と現在のrunを検証する。`send-keys` の照合範囲は既存どおり。明示取消、通信断、不正応答を実装と試験で照合した。
