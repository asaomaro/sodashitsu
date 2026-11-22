# 検証 · Linux TUIの複数ペイン表示と通常入力

実サーバー、通常の認証付き管理WS、外側と各内側の実PTYを使用した。外側PTYから取得したANSIを再現し、全ペインの一意の本文、選択中の見出しと `active` を確認した。

- AC1。1・9・32ペイン。既存のフォーカスを初期対象に使用し、前後の移動と端での折り返しを確認した。他のペインを同じ画面に置いたまま、全ペインの本文が残った。停止ペインだけの場合は `no running pane` を表示し、入力を送らず通常終了した。
- AC2。最初の確認を中継で保留し、描画前の文字は内側PTYとWSに届かなかった。対象のrunへ通常キー・UTF-8の日本語・テキスト貼り付け・通常のCtrl+Vを送った。既送信の応答を中継で保留すると選択は動かず、未送信の文字と待機中に打った文字を破棄した。保留を解除すると選択が進み、次のrunは解除後に打った入力だけを受けた。
- AC3。既送信の応答を保留したまま認証失効・切断・run交代を起こした。元の画面・termios・貼り付け設定を復元し、外側シェルで再入力できた。新しいrunに保留した文字は届かなかった。

## 実PTYの失敗対照

複数ペイン閲覧の配布候補 `0fda2191` は同じスモークの最初の実PTYで対話に入れず失敗した。固定済みの配布候補を使用した。

```text
    baseline = start_probe(terminal)
    baseline = terminal.until(INPUT_QUERY)
AssertionError: outer PTY did not display b'\x1b[?2004$p'
```

実装後の配布ビルドは次の6件に合格した。

```text
ok 1 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 9 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 32 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok a held input reply delayed selection and discarded old queued and physical input
ok logout, transport cut and replacement of a run restored the real TTY without replay
ok a tab with only stopped terminals explained why input was unavailable
```
