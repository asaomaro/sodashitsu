# レビューガイド：通常TUIの機器内通知一覧

## 目的と範囲

通常Linux `soda` の `Ctrl+B`、`Shift+O` から、別workspaceの現在の入力待ち・完了・先送りを見つけ、明示判断または同じrunへ戻る。現workspaceの待機件数と登録SSH先の従来範囲は維持する。監査履歴や旧Node保存の互換readerは追加しない。

## 所有と公開

```mermaid
sequenceDiagram
 participant U as 通常TUI一覧
 participant C as 同じ管理WS
 participant H as 通知Hub
 U->>C: inbox subscribe(watch UUID)
 C->>H: normal grantと現行資格を検査
 H-->>C: 全64件以内の保護された候補
 C-->>U: watch/revisionと現行通知
 U->>C: 明示判断（既存Decisions writer）
 U->>C: close/unsubscribe
 C->>H: 購読ownerを破棄
```

`crates/server/src/runtime/ws/notifications/inbox.rs` は既存live通知の送信直前の保護を再利用する。Hubのglobal世代は弱参照で、最後の一覧購読を閉じると保持せず、現workspace購読と独立する。遅い旧応答・旧資格・置換・dropに同じowner境界を使う。

## 表示から入力への境界

`crates/tui/src/view/tab/inbox.rs` のShownはnotice/runだけでなくtabも保持する。所属・行が変わると選択を外し、別行を勝手に確定しない。w/t/pは識別可能なID幅を確保し、24列6行未満や未確認状態では確定不可。Enterは判断を書き換えず、表示したtabを現状態と再照合し、描画・ACKと通知確認が済むまで通常入力を止める。

`crates/tui/src/connection/tab/inbox.rs` が同じ管理WSのwatch/revisionを照合し、解除応答のwatchも検査する。先送り・対応済みは既存の単一Decisions writerが所有し、Escで受理済み保存を失わず、応答不明を自動再送しない。

## 確認範囲

関連Rust344件に加え、通常binaryとprivate実PTYでVue双方向、同run/PID入力、所属変更、切断、confirm保留、資格logout、通常再起動・server再起動、ページ・マウス・貼付隔離を確認。実SSH scopeと隔離固定Codexのローカル完了を別経路として確認した。旧通常で実identityアサートが失敗し、同じ保存済み修正pairで再通過。外部worktreeの正式起動と最終独立点検を通した。実行した各候補と失敗履歴はtest-resultに保存している。他OS・新たな遠隔横断一覧・性能は未受入。
