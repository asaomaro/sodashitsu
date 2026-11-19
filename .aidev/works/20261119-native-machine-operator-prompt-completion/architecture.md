# 構造 — 追加指示の入力結果

```mermaid
flowchart LR
    A["Aで確定した入力結果"] --> Relay["Aの通常ログインと元のPin"]
    Relay --> Bridge["Bの専用チャネル"]
    Bridge --> Store["現在の元アプリ・PJ・Actor・引受・run・指示"]
    Store --> History["Bの受付台帳へ結果を一度保持"]
    History --> SDK["元の拡張の状態照会"]
```

結果値と対応する応答の型は `crates/tasks` が持つ。Bの既存台帳が本文を渡した後の指示IDへ一度だけ結果を記録する。物理接続を失った場合は入力結果の確定と不明を区別し、同じPJを使う元の拡張が照会できる。Aの実入力と受け止め方は、後続でAの現在runを所有する処理に接続する。
