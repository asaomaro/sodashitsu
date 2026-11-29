# レビューガイド: 通常TUIのワークスペース管理

## 変更概要

Linuxの通常 `soda` で、ワークスペース作成・UTF-8改名・配下プロセスを含む確認付き終了を完結できる。Vueや既存の汎用管理入口は変更しない。遠隔と明示固定tabでは案内だけを表示し、管理要求を送らない。

## 処理の流れ

```mermaid
sequenceDiagram
    participant T as 通常TUI
    participant A as ローカルactor
    participant P as PTYと保存
    T->>A: 表示中のscope/run/layoutでinspect
    A-->>T: 対象・配下数・起動設定・digest
    Note over T: 完成確認画面、通常入力を保留・破棄
    T->>A: 単独の確定キーと同じdigest
    A->>A: 最新の全配下run・focus・構成を再照合
    A->>P: 共通Changeの保存・開始/停止
    A-->>T: 完了／拒否／結果不明
    T->>A: 最新構成を読む
    Note over T: 同じrunとlayoutを証明し、描画・ACK後にfresh入力へ戻る
```

## 点検の要点

- `crates/server/src/runtime/panes/workspace_management.rs`: 順序付きの全構成、背景tabも含む全run、global focusのNone、workspace数をdigestへ含める。出力の更新で確認を無効にしない。
- `crates/server/src/runtime/http/workspace_management.rs`: ローカルの専用入口。既存grant/表示証明を共用し、HTTP取消で受付済み処理を捨てない。
- `crates/tui/src/view/tab/workspace_management.rs`: 更新は一回だけ。結果不明で自動再送せず、最新構成と実表示接続の照合を経て戻る。作成元runが変わった場合はUUIDを示して安全終了する。
- `crates/tui/src/view/tab.rs`: 同scope再表示で既存tab_returnを消さず、別scopeでは破棄する。任意長の名前より入力・停止状態を先に表示する。
- `scripts/smoke_terminal_workspace_management.py`: 完成VT、実PTYの番兵不達/fresh応答、全子PID回収、応答喪失、preACK、実SSH、自然終了とtermios復元を観測する。

## 検証と制限

Rust126＋実TTY37の163 unique、再実行は重複加算しない。最終レビューR1の終了予告不足は28列の表示へ修正し、完成画面のassertと最後/停止workspaceの自然終了で検証した。修正差分の独立R2は残指摘0件。

停止後Busy/保存障害の新経路への物理的な注入はしていない。共有分類の試験と適用経路の照合が根拠であり、全障害のE2E実測とはしない。各候補・負対照・正式起動確認は [テスト結果](test-result.md) と [証跡](evidence/t3-verification.json) を参照。
