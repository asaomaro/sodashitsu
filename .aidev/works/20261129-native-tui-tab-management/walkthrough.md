# レビューガイド: 通常 TUI のタブ管理

## 目的と変更

Linux ローカルの通常 soda で、タブ追加・UTF-8 改名・確認付き終了を行い、描画済みの端末へ入力を戻す。Ctrl+B の c / , / & を使う。固定タブ指定と遠隔接続は要求を送らず案内する。

## 処理フロー

```mermaid
sequenceDiagram
    participant V as TUI
    participant H as private HTTP
    participant A as pane actor
    V->>V: 同 read の入力を分離、投影停止、対象証明を捕捉
    V->>H: grant + focus + layout/run + action（1 回）
    H->>A: 認証済みの型付き要求
    A->>A: 表示証明・全 pane 集合を照合、既存 domain で適用
    A-->>V: 成功 / 適用前拒否 / 結果不明
    V->>V: 接続 snapshot の focus と UUID/run/layout を照合
    V->>V: 描画・ACK 後に入力を解禁、照合不能なら安全に退出
```

## 主要な変更箇所

- `crates/protocol/src/local_tui.rs`: 厳密な型付き要求・結果。空 struct variant と required nullable により余分なフィールド・必須項目欠落を拒否する。
- `crates/server/src/runtime/http/tab_management.rs:41`: private 限定の認証・結果分類。public 経路に操作を公開しない。
- `crates/server/src/runtime/panes/tab_management.rs:20`: actor 内で証明を再照合。適用後の終了失敗を結果不明とし、ShutdownIncomplete の fault も保持する。
- `crates/tui/src/view/tab/tab_management.rs:94`: 入力所有と操作・取消・復帰。更新の自動再送はしない。最後のタブの終了で自動生成しない。
- `crates/tui/src/connection/tab.rs:941`: 実際の接続 snapshot の focus を照合する。成功応答直後の別クライアントによる選択変更でも、別対象への入力を解禁しない。
- `crates/tui/src/view/tab.rs::is_boundary`: 未対応 MoveTab を入力バッチの切捨て境界にしない。固定/遠隔の同 read の通常入力を保持する（D13）。
- `scripts/smoke_terminal_tab_management.py`: namespace 内の通常入口・完成 VT 画面・実子 PTY と PID・HTTP/SSH 観測を使う。

## 検証と限界

関連 Rust 108 件・実 TTY 9 経路・既存回帰 16 経路と 7 つの実負対照を確認した。負対照後は cmp/hash/mode を照合し、保存済みの同じ正例で再合格を確認した。コミット済み別 worktree の起動確認も合格し、test-result.md と evidence/formal-smoke.json に記録した。同じ9経路の再実行は unique 件数へ加算しない。実 Close Busy の停止と応答は直接注入していない。Linux ローカル通常入口が受入範囲であり、遠隔編集や他 OS の受入へ拡張しない。
