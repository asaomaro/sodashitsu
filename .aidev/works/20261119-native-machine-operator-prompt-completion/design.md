# 設計 — 追加指示の入力結果

Bが専用取得で指示の本文を移し、同じ指示が `delivering` になった後、Aはその指示の結果を専用要求で確定できる。 `runtime/tasks/operator/machine.rs::transfer_operator` の既存のActor、対象アプリ、物理PJと引受の照合を使う。AのRelayは同じ通常ログインとPinに限って受け付ける。

要求は `action: "finish_prompt"`、`workspace_id`、`request_id`、`claim`、`run_id`、`instruction_id`、`result`。結果は固定の `sent`、`failed`、`unknown` で、要求の起源はAが現行runで記録した結果。応答は `action` と同じ4対象のID（workspace、request、run、instruction）。必須項目と値は厳密に検査し、本文や引受値は応答の欄に含めない。

Bは現在のActorと元のPJで、引き渡した指示のIDと確定していない状態を照合し、一回だけ結果を持つ。送信側の応答を受け取れない場合にも、本文は一度移したままとする。Actor失効時は取得前の本文を解放し、すでに確定した結果を保持する。引き渡した直後の切断で結果を受け取れなかった場合は元の拡張に `unknown` を返す。元のアプリ・拡張世代・物理PJ・期限を照合したときにだけ状態を取得できる。

Aの実PTY書込みに対する結果分類は後続の実行工程で決める。 `sent` はAが明示した入力の完了であり、担当の作業完了とは別。

## 受け入れ基準との対応

- AC1 同じ物理Actor、引受、元の依頼・run・指示を検査し、結果を一度だけ受理する。
- AC2 固定結果を同じ元の拡張への公開状態へ反映する。
- AC3 元のPJとアプリの有効性を確認し、回線を失った場合の確定と不明を区別する。
- AC4 実SSH、状態照会、別Actorと関連しないID、通常HTTP境界、応答喪失を観測する。
