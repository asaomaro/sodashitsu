# 調査 — 追加指示の物理接続と引き渡し

- `crates/tasks/src/machine_operator.rs` と `crates/server/src/runtime/machines/proxy/operator.rs` は専用のOpen、対象の相関、有界なメッセージを持つ。 `Claim` は現在の物理Actorと依頼で一回に確定し、`Finish` は元の引受値でAの起動後の `workspace/tab/pane/run` を台帳に固定する。物理接続を置き換えても元の引受値は利用できない。
- `crates/server/src/runtime/tasks/operator/prompt.rs` はBの元拡張から一回の追加指示を受理し、固定の `instruction_id` と本文を保持する。 `Queued` には受付と `machine_operator::Instruction` がある。この形式は通常の `Claim` でも64 KiBのUTF-8をJSONで保持できる。
- `crates/server/src/runtime/operator_requests/machine.rs::report_result` はAの元通常ログインと元のPinで通知する。通知は画面の開閉と区別される。次の実行工程では同じ制約を引き渡しの呼出に使い、Aの現在のrunと観測を先に確かめる。
- 元版の `docs/plugin-agents.md`「状態と追加指示」では `queued`、`delivering`、`sent`、`failed` を区別する。Bが引渡しを確定した後に返信が失われても、自動再送しない。Aが入力を確定するまでは作業開始や受信を推定しない。
