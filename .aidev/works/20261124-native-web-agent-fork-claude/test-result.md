# 試験結果 · Vueの会話分岐

外部の固定 `1b777cf7` を配布版で起動した初回試験では、確認を連続で開くと同じrunの観測間隔のため確認を完了できない場合があった。通常画面の通知は、表示中の通知と閉じているフォームの両方に同じ文言があり、試験では表示中の通知欄を指定する必要があった。

```text
Expected: "available"
Received: "preview_failed"
Error: strict mode violation: getByText(/分岐の結果を確認できませんでした。/) resolved to 2 elements
Error: strict mode violation: getByText('分岐先の実行が変わりました。', { exact: true }) resolved to 2 elements
```

生ログは `/tmp/soda-web-fork-acceptance.RaJ8oV/exact.log`。事前確認の明示的な `capacity` だけを300ms間隔で最大2回再照会する。同じ選択と物理接続を毎回照合し、開始は再送しない。通知は表示中の欄を観測する。

固定 `4440da14` ではブラウザの切断と子のrun交代が通過した。子を正常に操作する試験では、可変長のブラウザ端末に描いたフィクスチャの下端行がアクセシビリティツリーに現れなかった。子の状態はブラウザが受信して通知した結果で確認し、固定のプロンプトと通常入力の応答を端末の表示範囲に置く。

```text
Locator: locator('.pane-surface[data-active=true]').locator('.xterm-accessibility-tree')
Expected substring: "? for shortcuts"
1 failed
2 passed (31.4s)
```

生ログは `/tmp/soda-web-fork-acceptance.RaJ8oV/exact-r2.log`。

事前確認の容量対照は、修正前の固定クライアントで `AssertionError: promise rejected "Error: capacity { code: 'capacity' }" instead of resolving`、修正版でClientの142件が通過した（`negative-preview-retry.log`、`/tmp/soda-web-fork-preview-regression.log`）。

固定観測は可視の最終24行を対象にする。ウィンドウの可変寸法でプロンプトがその範囲を外れた試験の生出力は `browser-r3-with-r2-binary.log` の `Expected: "awaiting_input"` / `Received: "detected"`。フィクスチャは最終24行に表示し、端末のSIGWINCHごとに現在の画面を再描画する。
