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
