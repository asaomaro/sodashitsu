# 独立点検 · 接続先マシンのWebプレビューを管理する

## 上流文書

要件では直接の並行起動と一度限りの証明、別管理WSと旧世代、物理終了前後の共通枠を明示した。最終要件点検の指摘は0件。設計では連携値を先に発行する `view_id` とB採用後の `viewer_id` に分けた。構造では照会WSをBの失効・A待受の回収まで保持し、常駐チャネルと区別した。タスクは失効の入力と観測点を分け、構造とタスクの最終指摘は0件。

## タスク点検ログ

### T1

- R1 should。現在のPinの期限を実muxをロックした後に再確認する。通常と操作WSを束縛した公開は同じ確認を使い、期限に達したら送出コールバックを呼ばない。

R2の残指摘は0件。実muxを使う期限試験1件、既存のローカル制御16件が成功した（`/tmp/soda-native-preview-remote-t1-cutoff-rebuilt.log`）。プロトコルの制御ワイヤ4件が成功した。隔離した実OpenSSHで、同じ操作WSの再発行、別操作WSの別値、別ログイン拒否、機器と物理世代の不一致、全体32件の次の拒否と閉鎖後の再受付、切断と新世代を確認した（`/tmp/soda-native-preview-remote-t1-smoke-r2.log`）。実SSH切断の確認は、B画面WSの実EOFと新しい接続を観測してから古い経路を照合する。

最終期限確認を外した負対照は、この実muxへのコールバックを誤って許可した（`/tmp/soda-native-preview-remote-t1-cutoff-negative.log`）。

```text
assertion `left == right` failed: an expired scope reached the publication callback
  left: Some(true)
 right: None
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1138 filtered out; finished in 0.77s
```
