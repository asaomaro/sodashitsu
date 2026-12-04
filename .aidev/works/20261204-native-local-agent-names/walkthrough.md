# レビューガイド

名前は入力権限を変えず、現在の物理担当にruntime metadataとして付ける。構造の詳細はarchitecture.md、一次source根拠はprimary-notes.md、受入証拠はtest-result.md。

```mermaid
flowchart LR
  A[通常WSの命名・起動予約] --> B[Namesの単一mutex]
  C[既存workerのfresh物理観測] --> D[ownerのSource確定点]
  D --> B
  B --> E[観測・既存Web/TUI表示]
  B --> F[元WSの初期名確定結果]
  F --> G[同UUIDの準備確認]
```

Namesはライブ名・未確定予約・Bound結果を同じ保持区間で公開する。Source→通常grant→run→Namesの順と、解除したpin/grantを保護区間外で破棄する点が重要。5秒の観測UUID失効と物理実行像の寿命を分け、後の新操作だけ名前を回復する。解決済み4UUID・初期名後のready UUIDは固定する。元WS切断は未確定だけを解放し、確定後のライブ名は保持する。CLIは不明を自動再送しない。
