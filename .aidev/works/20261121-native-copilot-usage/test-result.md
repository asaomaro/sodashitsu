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
