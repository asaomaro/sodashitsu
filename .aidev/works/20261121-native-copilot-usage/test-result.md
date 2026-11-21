# テスト記録 · GitHub Copilot CLIのペイン別利用状況

## T2の対照試験

取消と集計採用を順序付けるガードを外すと、取消済みの候補で保存済みの位置が進んだ。同じ試験はガードを戻して通過した。

```text
test source::copilot_usage::tests::copilot_usage_cancellation_retains_the_last_committed_scan ... FAILED
called `Result::unwrap_err()` on an `Ok` value: ()
assertion `left == right` failed
  left: 255
 right: 170
```

## T3の対照試験

機器のrealmとrunを残したまま、送信キューに入った利用状況の応答をBの物理送信前で止め、報告するセッションを交換した。物理送信で報告の照合を外すと旧WSへ返信ID 3が届いた。ガードを戻すと旧WSのID 3は届かず、同じ機器realmで現在の集計を取得した。

```text
assertion `left != right` failed: a retired B socket sent a protected usage result
  left: Number(3)
 right: 3
```
