# 試験結果 · Vueの会話分岐

外部の固定 `1b777cf7` を配布版で起動した初回試験では、確認を連続で開くと同じrunの観測間隔のため確認を完了できない場合があった。通常画面の通知は、表示中の通知と閉じているフォームの両方に同じ文言があり、試験では表示中の通知欄を指定する必要があった。

```text
Expected: "available"
Received: "preview_failed"
Error: strict mode violation: getByText(/分岐の結果を確認できませんでした。/) resolved to 2 elements
Error: strict mode violation: getByText('分岐先の実行が変わりました。', { exact: true }) resolved to 2 elements
```

生ログは `/tmp/soda-web-fork-acceptance.RaJ8oV/exact.log`。事前確認の明示的な `capacity` だけを300ms間隔で最大2回再照会する。同じ選択と物理接続を毎回照合し、開始は再送しない。通知は表示中の欄を観測する。
