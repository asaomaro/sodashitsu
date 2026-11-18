# 別マシンの操舵室につなぐ

接続元 A の操舵室で接続先 B を登録し、B の現在の実行をワークスペースから操作する。実 OpenSSH の接続と、B の操舵室へ到達したことを別々に確認する。

```mermaid
flowchart LR
    Browser[ブラウザーまたは sodactl] --> Auth[A のログインと操作範囲]
    Auth --> Pin[A の現在の接続先と接続世代]
    Pin --> SSH[システム OpenSSH]
    SSH --> Bridge[B の soda bridge と OS 認証]
    Bridge --> Service[B の操舵室の HTTP と WebSocket]
    Service --> PTY[B が所有する端末]
```

- [Rust の登録・接続管理](../../../crates/server/src/runtime/machines/README.md) は保存台帳の変更を直列に扱う。操作 ID の照会には発行時の起動 ID を使う。通信が途切れた操作や入力は再送しない。
- [B のブリッジ](../../../crates/server/src/runtime/bridge/README.md) は OS から得た接続元 UID を検証し、通信専用の一時認証を発行する。通常ログインの Cookie は A に留まる。B が端末を所有するので、A の終了や無効化では端末を止めない。
- [Vue の切替と操作履歴](05-ui/walkthrough.md) では、現在のワークスペースと管理画面のログインを区別する。B のサーバープロセスが変わると、以前の選択を復旧できるとみなさず、利用者の選び直しを待つ。
- [利用方法と検証範囲](../../../docs/machine-bridge.md) に端末・管理・読み取りの現行対応、既存 SSH 設定の使い方、実機検証の範囲を記載した。
