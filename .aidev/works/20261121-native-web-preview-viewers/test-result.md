# テスト結果 · 開発Webアプリの表示先

## 実行結果

- Linuxの隔離サーバー2台の実OpenSSHを使用。配布用にビルドしたVueを埋め込んだ開発ビルドで、実Chromiumの機器切替と実PTYからのCLI一覧を1件の結合試験で確認した。
- Rustの表示許可と候補管理の関連14件、Vueのクライアント試験80件が成功。
- 隔離サーバーの2つの実PTYで、操作対象のID、別の実行の空一覧、余分な `--pane` の終了コード2、解除後の空一覧を確認した。

## 受入基準

- AC1: pass。同じChromiumの2画面で別の表示先IDを取得した。時刻を30秒進めて画面と実CLIで同一IDの更新を照合した。別画面の明示取消で、そのIDだけが消えた。元WSで許可を取り消した状態で次の自動更新を行い、サーバーの `preview_not_found` が画面へ出たことと再登録されないことを確認した。90秒の期限境界はRustで時刻を制御した。
- AC1: pass。パネルを閉じた後に保留していた実WS登録を通すと、同じ画面の解除が後に届き、実PTYの一覧が空になった。閉じた後に時計を65秒進めても送信がない。実際に確定済みの許可の返信をChromiumまで届けずに5秒の期限を進めると、元WSと画面が失効して実PTYの一覧は空、新WSに再登録は発生しなかった。
- AC2: pass。同じrunに入った2つのID、別の実ペインの空一覧、旧run・他のWSの期待IDの拒否を確認した。端末を停止して同じペインを起動すると、画面の許可は閉じて、新runで一覧は空。32件の枠・更新の同一IDと期限は単体試験で確認した。
- AC3: pass。別のタブのAと選択先Bの実PTYでそれぞれ自分のIDだけを取得した。実OpenSSHを物理切断し、Bの元WSと画面の終了、再許可前のBの空一覧、Aでの旧scopeのupgrade拒否を観測した。新scopeで明示許可するとBに別のIDが出て、Aの画面と実CLIのIDは同じだった。

## 対照試験

解除の曖昧な競合を受理済みとして扱う処理と、閉じた画面の送信待ち更新を止める修正を入れる前の出力。

```text
FAIL  tests/client.test.ts > preview viewer permissions on the original socket > retires its exact connection when a changed response leaves removal uncertain
AssertionError: expected false to be true // Object.is equality

- Expected
+ Received

- true
+ false

FAIL  tests/client.test.ts > preview viewer permissions on the original socket > drops a queued renewal for a closed view and still sends its release
AssertionError: expected [ 'preview_watch', …(2) ] to deeply equal [ 'preview_watch', 'preview_unwatch' ]

- Expected
+ Received

  [
    "preview_watch",
+   "preview_watch",
    "preview_unwatch",
  ]
```

修正後は、確定できない解除で元WSを閉じ、別接続に再送しない。送信待ちから閉じた画面の更新だけを落とし、解除を送信する。回帰2件はいずれも成功。
