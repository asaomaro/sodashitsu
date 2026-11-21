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

## 配布版試験R1の失敗

`d04d5dfc` の同一サイズ書き換えfixtureで、検証印の外を書き換えた要求が古い累計を返した。

```text
test source::copilot_usage::tests::copilot_usage_checks_append_checkpoints_and_rebuilds_on_observed_rewrites ... FAILED
assertion `left == right` failed
  left: 28
 right: 36
test result: FAILED. 70 passed; 1 failed
smoke: fail (exit 101, 9 本)
```

この環境の隔離した同サイズ書き換え1000回では、mtime・ctime・inodeの全観測値が同じ書き換えが936回あった。今回のfixtureは両検証範囲の外側を書き換えるため、この条件では変更を識別できない。再集計の試験はファイルの観測時刻を明示変更して確認し、観測できる条件を設計と利用文書に記した。修正後のローカル対象8件は成功した。
