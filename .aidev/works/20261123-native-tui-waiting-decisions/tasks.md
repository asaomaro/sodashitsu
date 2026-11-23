# タスク · Linux端末の通知判断

## 実装方針

プロトコルの照合、接続の状態、端末画面の操作、結合試験を別差分にする。T1〜T3を独立点検し、既存の永続化は通常経路のまま使う。

## 作業順序と依存関係

T1で既存の共有判断の型を補う。T2で同じWSで購読し、操作の境界を含めた状態を作る。T3で待機一覧の表示・入力をつなぎ、T4で固定実機検証を行う。

## リスク / 留意点

押下時刻から実行が入れ替わる間と、結果または購読のどちらかだけ先に届いた場合を明示してテストする。通信が途切れたときの再送と、別ワークスペースの決定を表示することを防ぐ。

## タスク

- [x] T1: 既存の判断更新の送信型と厳密な結果の照合を追加する。
      対象: `crates/protocol/src/notifications.rs` / Research A2
      依存: なし
      AC: AC1, AC2
- [x] T2: 通常TUIの同じ管理接続の共有状態と、判断相関・同期と単発の書込みを結線する。
      対象: `crates/tui/src/connection/tab.rs` と `connection/tab/waiting.rs` / Research A1–A3
      依存: T1
      AC: AC1, AC2, AC3
- [ ] T3: 待機一覧の状態・選択・操作と復元の入力境界を統合する。
      対象: `crates/tui/src/view/tab.rs::show_waiting`、`view/tab/waiting.rs`、`input.rs` / Research A3
      依存: T2
      AC: AC1, AC2, AC3
- [ ] T4: 本物の待機、もう一方のWSと状態保存、古い行、描画復元と切断を実PTYで確認する。保存を遅らせ、期限を過ぎた後で先に状態が返っても二件目を送らないことも検証する。未確定の判断を残した再接続後は手動の判断キーでも送信せず、未確定の判断がない再接続後は再び操作できることを確かめる。
      対象: `scripts/smoke_terminal_waiting_list.py` と `crates/server/src/runtime/panes/tests/notification_ws.rs` / Research A2, A3
      依存: T1, T2, T3
      AC: AC1, AC2, AC3
