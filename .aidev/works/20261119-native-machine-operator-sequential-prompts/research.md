# 調査 — 同じ起動担当への連続追加指示

- 原版の `WorkAgentRequests.ts` は起動依頼ごとに一件を受付中または引渡し中とし、前件の確定後は別名を受け付ける。同名の繰り返しは元の受付を返す。保存済みの従来データを取り込む処理は今回の追加機能に必要ない。 [/workspaces/sodashitsu/packages/server/src/work/WorkAgentRequests.ts](/workspaces/sodashitsu/packages/server/src/work/WorkAgentRequests.ts:149)
- Rust版のBは `Option<PromptRecord>` 一件を所有する。受付は本文を最大64KiB保持し、引渡しでは本文を取り出す。別名競合と、確定した受付の再照会を扱う。現行の元依頼は作成から10分で失効する。 [Bの受付](../../../crates/server/src/runtime/tasks/operator/prompt.rs) [元依頼の状態](../../../crates/server/src/runtime/tasks/operator.rs)
- Rust版のBの専用 `TakePrompt`、`CheckPrompt`、`FinishPrompt` は元Actor、引受、起動済みrun、現在の物理PJを通る。結果の不明と切断は既存の終端として扱い、再取得で本文が出ない。 [Bの専用経路](../../../crates/server/src/runtime/tasks/operator/machine.rs)
- Rust版のAは最初の一件で送信と結果確認を終え、ファイルを単独で回収する。PTYは最初の会話、待機世代、普通の認証、物理Pinを保持し、750msと待機・登録の最短期限で試みる。次の待機を観測するとき同じ認証・会話・runを再利用できる。 [Aの送信経路](../../../crates/server/src/runtime/operator_requests/machine/followup.rs) [A実入力の検証](../20261119-native-machine-operator-prompt-input/test-result.md)
- 正常な状態の返信はBの指示IDとrunを含む。両SDKの既存の追加指示と受付番号の状態照会を使えば、連続指示に専用のSDK入口を増やす必要がない。 [追加指示の型](../../../crates/tasks/src/extension_operator/prompt.rs) [実SDKのスモーク](../../../scripts/smoke_machine_operator_input.py)
- 元の結果を追い出さない固定上限を導入する。前件の確定応答が失われた場合や、同じ待機で先行の一件を処理済みの場合は確実に別の状態として扱う。取り扱うファイルは最大64KiBで、Bは同時に一件だけ本文を保有する。Aの保有は終端の受付数と同じ上限に従う。
