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

## 修正後の受け入れ

- AC1・AC-I1・AC-I2。現行の実PTYが報告した入力待ちを、ワークスペース・ペイン・run・待機UUIDと照合した。初期同期と再接続では一覧に載せ、後続の報告だけを表示した。同じ待機の再報告、可視ペイン、非可視ペイン、背景の場合を観測した。TabとEnterで通知を閉じ、一覧の同じUUIDが残った。到着時の端末フォーカスと、操作してペインを開いた後のフォーカスを確認した。
- AC2・AC-I3。実Chromiumの通知許可状態を読み、利用者の操作による要求、許可、拒否、利用不可を確認した。実通知の `show`、タグ、同じOriginの別タブからの無効化、許可の失効によるOS通知の閉鎖と、画面内通知の継続を観測した。
- AC3。二つのChromiumプロセスで同じ待機UUIDの画面内とOS通知を表示し、先送り・対応済みで両画面の両経路が閉じた。同じ管理WSで旧workspaceのライブフレームが着信した時も、現行UUIDの通知とペインを維持した。実OpenSSHで元機器の管理WSの終了、旧通知の再送とクリック、現行機器Bの別ペインへの移動と実SSH切断後の回収を確認した。旧待機の削除を保留して隠れたペインを別runに交代させ、クリックの照合が移動を止めた。ズーム解除応答の保留中に実行を交代させた場合も二度目の確認で移動を止めた。
- AC4。異なる9ペインの待機を順に発生させ、最古のUUIDだけが両経路で閉じ、残り8件が画面に残った。ブラウザーの時刻を進めた静穏区間で、通知用の追加管理WS要求が0件であることを観測した。

固定候補 `4bf8a18b` の外部worktreeで実Chromiumの9件が通過した（`/tmp/soda-native-notification-web-delivery-browser-4bf8a18b.log`）。配布プログラムは外部worktreeの `764bc544` でリリースビルドし、両候補のRustソース、依存定義、Vueソース、配布資産が一致することを確認した。実ブラウザー起動時にも、配布バイナリから返る資産と候補の資産を照合した。

## 起動確認

`4bf8a18b` の外部worktreeで型検査、Vueの123件、配布バイナリの実PTYスモーク、書式と作業ツリーの清浄性を確認した。共用の `--web` がこの通知specも起動するため、全体のスモーク設定では同じブラウザー試験を重複指定しない（`/tmp/soda-native-notification-web-delivery-smoke-4bf8a18b.log`）。

```text
Test Files  3 passed (3)
     Tests  123 passed (123)
ok notifications: real PTY reports, two WS sessions, durable decisions, fresh run after restart
smoke: pass (exit 0, 4 本)
```

## 許可を撤回した時の負対照

`4bf8a18b` と同じ配布資産でズーム解除の応答を保留すると、まだペインを移動していない段階で画面内通知が消えた。許可を途中で取り消す回帰試験は、その時点で通知を保持していることの確認で落ちた。修正では選択確定まで配信を所有し、許可の撤回でOS経路だけを回収する（`/tmp/soda-native-notification-zoom-permission-negative.log`）。

```text
Locator: locator('[data-notification-toast]')
Timeout: 8000ms
Error: element(s) not found
```

## 最終の配布候補

固定候補 `93765fbc` の外部worktreeでリリースビルドし、Vueの123件、実Chromiumの10件、実PTYスモーク、書式とクリーン状態の起動確認4本が通過した。ズーム解除を保留した間も現行通知が残り、実行の交代では二度目の照合で移動を止めた。同じ保留中にOS通知の許可を取り消した場合は画面内通知を維持し、OS経路を閉じて移動とウィンドウフォーカスを止めた（`/tmp/soda-native-notification-web-delivery-fixed-93765fbc.log`）。

```text
     Tests  123 passed (123)
  10 passed (1.4m)
ok notifications: real PTY reports, two WS sessions, durable decisions, fresh run after restart
smoke: pass (exit 0, 4 本)
```

## 未検証の穴

実ChromiumはOS通知の許可と実 `Notification` オブジェクトの `show`、閉鎖を観測する。ヘッドレス環境で、通知センターの描画や利用者がトレイでクリックする操作の代わりに、そのオブジェクトから捕捉したクリックのコールバックを実行した。Linux以外のOSの表示、端末版、デスクトップエージェントは各受け入れ作業に残る。
