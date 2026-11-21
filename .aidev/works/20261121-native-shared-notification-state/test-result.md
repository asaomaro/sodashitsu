# テスト結果 · 通知の先送りと対応済み

## 対照試験

同じ実PTY上の待機について、担当前確認での拒否では元IDを保持し、その後の追跡付き入力で本文とEnterの書き込みが成立してから一覧を確認した。修正前は、その時点でも通知が現行だった。

```text
assertion `left == right` failed
  left: Some(Notice { notice_id: 6c547419-c843-4306-a1a4-90803182a0e1, kind: Waiting })
 right: None
```

修正後は書込み前の拒否では元IDを維持し、実入力後の現行通知は空になった。元の実行を終了する前に待機状態を確認し、再起動したペインで旧IDが使えないことを確認した。

WebSocketの終了を、書き手がキューから取り出した後とHubの受理前の間で止めた。元WSの通常の取消通知はテストで意図的に保留した。元WSの終了処理を受理ガードに伝える前は、終了済みの要求を保存した。

```text
assertion `left == right` failed
  left: Object {"notices": Array [Object {"at": Number(1795272170354), "kind": String("waiting"), "notice_id": String("ab85ee22-15f4-4619-b08b-f677c74e3c64"), "pane_id": String("723700eb-5724-47a9-8709-17cd01fbe028"), "run_id": String("04b32944-b173-48eb-b3ea-36a0e72459a6"), "status": String("deferred"), "workspace_id": String("85f8cc88-4f37-408b-9534-fc0456092e31")}], "revision": String("1")}
 right: Object {"notices": Array [], "revision": String("0")}
```

取得応答をエンコードした後、元runを継続したまま通常入力を受け付けて別の待機を報告した。通知世代の送信時照合を追加する前は、旧IDの成功応答が届いた。

```text
assertion `left == right` failed: {"id":2,"result":{"notice":{"kind":"waiting","notice_id":"f6877dcf-12f8-4e1d-9d61-d617ed3e281e"}}}
  left: Null
 right: Object {"code": String("notification_changed")}
```

修正後は通知の未発行状態と異なる待機のどちらも、旧世代の成功応答を送る前に拒否した。置換前の失敗では操作元に `persistence_failed` を返し、確定済みの時刻・版・ファイルを維持した。実ファイル置換後のエラーでは、操作元にも購読側にも成功を送らずに接続を閉じ、再起動後に置換済みの記録を一件読み込んだ。

## 受け入れ基準の観測

- AC1 · 実PTYのClaude Codeフック形式を配布CLIの通知報告に渡す。二本の通常ログインWSで同じID、同じ状態の再報告でも同じID。別の実PTY、異なる会話の報告、見つからない通知、旧run、失効資格を拒否。通常入力と追跡付き実入力の後に空、新しい待機は新ID。
- AC2 · 先送りの確定時刻は別の接続の取得と購読で同じ。対応済みを先に確定し、後着の先送りでも状態を維持。書き手の受理前に元WSを閉じても保存されず、受理後の終了では別の接続・ファイルが旧IDの確定を一件だけ示した。再接続後は最新確定版を取得した。
- AC3 · 512件と513件目、時計の戻り、両判断の7日ちょうどの境界を検証。実際のサーバーを同じstateで起動し直した後も確定判断を読める。旧runの更新を拒否し、新runの通知IDには旧記録を適用しない。
