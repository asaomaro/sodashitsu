# 構造 — 追加指示の物理接続と引き渡し

```mermaid
flowchart LR
    A["Aの専用要求"] --> Relay["現在の物理Pinと通常ログイン"]
    Relay --> Bridge["対応するBの専用チャネル"]
    Bridge --> Gate["現在のActor・引受・PJ・元の依頼・Aのrun"]
    Gate --> Queue["Bの既存受付台帳"]
    Queue --> Result["相関した一件の本文、または空の結果"]
    Queue --> SDK["元拡張の受付と引渡し状態の照会"]
```

通信型と本文の上限は `crates/tasks`。AのRelayは通常の認証と物理接続を検査する。Bの既存台帳は一度に限って本文を応答へ移し、指示IDと引渡し状態を残す。A端末への入力は、この結果を受け取った後の別工程で、現在のrunと待機条件の照合を経て行う。
