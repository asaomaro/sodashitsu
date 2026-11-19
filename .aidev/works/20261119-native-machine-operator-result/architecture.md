# 構造 — 操作元の担当起動結果

Aの起動台帳とBの依頼台帳は、現在の物理接続の専用プロトコルだけで結果を受け渡す。Aは実行したプロセスを従来どおり所有し、Aの終了結果の見方をBの返信の有無に依存させない。Bは元の依頼と照合して結果を一度だけ受理する。

- `crates/tasks` は秘密を出さずに伝送する結果、Aの実行先の型、元の拡張へ返す状態を持つ。RustとNodeのSDKは同じ状態を検査する。
- `runtime/tasks/operator/machine.rs` はBの現在のActor、依頼、元の拡張とプロジェクトを照合し、Bの依頼台帳を更新する。
- `runtime/operator_requests/machine.rs` はAの起動確定後、一回の通知を現在のRelayに渡す。通知に関わる通信と終了の所有には既存の上限を使う。

```mermaid
flowchart LR
  AJob['AのPTY起動の確定'] --> AState['Aの受付台帳']
  AJob --> AReport['Aの一回の結果報告']
  AReport -->|現在の専用チャネル| BLedger['Bの依頼台帳']
  BLedger --> Status['元の拡張の状態照会']
```

後続の追加指示は、Bの台帳に固定したAの実行先と、改めて確認する現在の実行状態を使う。この工程は追加指示の入力権限を作らない。
