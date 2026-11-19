# 調査 — 追加指示の入力結果

- `crates/tasks/src/machine_operator.rs` の `TakePrompt` は元のBのworkspace、依頼、引受、Aのrunを相関する。 `runtime/tasks/operator/machine.rs::transfer_operator` は元の物理Actorと現在のPJ、元の拡張アプリを再検査してから、本文を一度移す。
- `runtime/tasks/operator/prompt.rs::PromptRecord` は本文を移した後も同じ指示IDと `delivering` を持つ。確定する結果をこの受付へ置ける。本文は既に応答へ移っており、結果通知に本文を加える必要がない。
- 同じチャネルの起動結果 `Finish` は、物理Actorを失っても元のPJが有効な間はBで照会できる。追加指示では同じ区別で、入力結果を保持し、引き渡し済みで未報告なら不明を返せる。
- 元版の `docs/plugin-agents.md`「状態と追加指示」は、指示の実入力と担当の作業完了を別に扱う。入力が完了した判定自体はA側の後続境界に置く。
