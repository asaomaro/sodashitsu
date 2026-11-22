# 検証結果 · 操舵室Webの待機通知を届ける

## 固定候補と従来経路

外部worktreeの `136db769` で型検査とビルド、Vueの122件、Rustの通知25件、実PTYと二つの通常WSの通知状態、実Chromiumの8シナリオが通過した。ブラウザー開始時に配布バイナリのJavaScriptと固定候補の資産の完全一致を確認した（`/tmp/soda-native-notification-web-delivery-fixed-136db769.log`）。

最初の実ブラウザー試験では、端末入力でTabが処理され、端末の後ろに置いた通知の閉じるボタンに届かなかった。通知を端末より先に移し、受信時には端末フォーカスを維持し、画面操作へ移った後のTabとEnterで通知を操作できることを確認した。

## 負対照

横断点検で見つかったrun交代に対し、`136db769` の配布バイナリと修正後の試験を隔離して組み合わせた。対象の旧待機をブラウザーに残し、実PTYを終了・再起動した後も、古いOSクリックから現行通知を照合する要求が届かなかった。旧候補は次の述語で落ちた（`/tmp/soda-native-notification-validation-negative.log`）。

```text
Expected: true
Received: false
- Timeout 8000ms exceeded while waiting on the predicate
```

## 失敗の証跡

`764bc544` の実ブラウザー4シナリオは3件成功し、二画面のOS通知を扱う試験で1件失敗した。一つのChromiumプロセスの別コンテキストでは通知タグを共有し、一方へ配信すると既に表示されたもう一方の通知が閉じた。二つのChromiumプロセスを起動して、ブラウザーをまたぐ共有判断を確認するように変更した（`/tmp/soda-native-notification-delivery-current-browser.log`、`/tmp/soda-native-notification-web-two-chromiums.log`）。

```text
Error: expect(received).toEqual(expected) // deep equality
-     "closes": 0,
+     "closes": 1,
- Timeout 8000ms exceeded while waiting on the predicate
```

## 未検証の穴

実ChromiumはOS通知の許可と実 `Notification` オブジェクトの `show`、閉鎖を観測する。ヘッドレス環境で、通知センターの描画や利用者がトレイでクリックする操作の代わりに、そのオブジェクトから捕捉したクリックのコールバックを実行した。Linux以外のOSの表示、端末版、デスクトップエージェントは各受け入れ作業に残る。
