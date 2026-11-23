# 構造 · Linuxで引数なしのsodaを起動する

```mermaid
flowchart LR
    tty["Linux実TTYのsoda"] --> discover["現在のrootと所有者を確認"]
    discover -->|既存| local["同じ所有者のUnix接続"]
    discover -->|未起動| child["別セッションのsodaの子"]
    child --> lock["既存のstate dirロック"]
    child -->|準備通知| tty
    lock --> local
    local --> first["既存のタブを選ぶか最初のタブを作る"]
    first --> hub["既存のペイン状態変更処理"]
    first --> viewer["既存の操作用TUI"]
    viewer --> local
```

- CLIは入出力と起動待ちを所有する。起動済みの子は自分の終了処理、サーバー状態、ロックを所有する。
- 子と親の準備通知は親子間にだけある匿名パイプを使う。ロック競合の分類は既存の `StateInUse` を使う。
- 初期タブ要求だけをプライベートHTTPへ追加し、サーバーの認証世代とペインの状態変更順を再利用する。TUIの通常描画・入力・再接続の契約を維持する。
