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

## 固定配布版での確認

固定 `13fa8ee3`、外部worktreeで型検査、Vueの単体テスト187件、配布資産を使ったChromium8件が通過した。分岐の3件は通常の確認と取消・子の実PTY入力から準備完了、開始後の応答喪失と再送なし、選択中に状態読取りで実行の交代を示されたときに元の選択に戻ること。残り5件は再接続、狭い画面の外部操作、ネストされた端末の通常操作、グラフからの現行端末の選択とズームの解除。サーバーのSHA256、Vueの配布資産のSHA256、結果は `/tmp/soda-web-fork-acceptance.RaJ8oV/exact-narrow.log`。Vueの再生成と最初の固定版3件は `exact-r4.log` でも観測。実Claude本人のアカウントではなく、PTYの固定フィクスチャを使用。

旧配布版 `5c577892` に同じ試験を当てると、元の実行・通常入力までは成立し、分岐ボタンを探した段階で止まった。

```text
Error: locator.click: Test timeout of 60000ms exceeded.
Call log:
  - waiting for locator('[data-fork-opener]')
```

生ログは `negative-old-vue.log`。先行した広いテスト呼出しは、部分一致でSDK表示・拡張・登録の試験まで拾った。専用のフィクスチャバイナリを渡していないため、該当の30件は起動前に終了した。ネストされた端末のドラッグは1回だけ比率0.48で停止し、固定旧版と候補の個別再実行、候補の絞った受入では通過した（`baseline-zoom.log`、`candidate-zoom.log`、`exact-narrow.log`）。

## 独立レビューからの差し戻し

固定候補に開始の実結果と同じ要求IDの破損応答を渡した。画面は通信を退役させ、子は1件作られたが、分岐の結果が不明である通知を一般のエラーが上書きした。

```text
Locator: locator('.notice')
Expected substring: "分岐の結果を確認できませんでした。"
Received string:    "画面の更新を検証できませんでした。再接続してください。×"
```

生ログは `/tmp/soda-web-fork-acceptance.RaJ8oV/malformed-before.log`。

同じ実PTYでClaudeの報告を `SessionStart(source=clear)` に切り替えた負の対照では、古い確認で次の会話の子が開始された。

```text
Expected substring: "確認した会話が変わりました。"
Received string:    "分岐先の端末で確認入力を待っています。"
```

生ログは `/tmp/soda-web-fork-acceptance.RaJ8oV/stale-preview-before.log`。既存の報告失効gateと同じ範囲に公開用のUUIDを付け、確認した会話だけが開始できるようにした。

固定配布の最終候補 `13d6fb70` では、新旧接続と選択要求、親がなくなった場合、自分が行った移動、初回購読のrunの差替え、手動で選んだペインを同じように守ることをChromiumで観測した。分岐12件・既存の端末と再接続3件が通過し、対象のaidev起動確認も成功した。クライアント対象187件は直前の固定 `47acb729` で通過した。手動選択の回帰はその候補のEscで失敗した。再接続直後のテストを調べ、通常入力の前に実際の端末出力が再描画されることを待つよう試験を修正した。

生ログは `/tmp/soda-fork-final-revalidation.pMKery/{browser-only,web-smoke}.log`。旧候補の初回購読は `/tmp/soda-fork-review-r3.JtU65E/browser-subscription-control.log`、手動選択は `/tmp/soda-fork-final-scopes.fevCmn/browser-explicit-control.log`。実PTYには隔離したClaudeの報告・入力フィクスチャを使った。
