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

### T2

- R1 must。連携値付きの表示は通常のUUID指定だけでヘルパーを取得できないようにする。既存の手動ヘルパーは連携値なしのWatchを使う。自動画面が手動に切り替える場合は、連携付きのWatchを解除し、通常のWatchで新しい表示IDを得る。
- R1 must。同じ照会値の二重採用を異なるWSでも防ぎ、表示解除後も元の発行期限に届くまで採用済み記録を保持する。
- R1 should。Bの管理ヘルパーは最初の割当期限を過ぎると、そのチャネルを閉じる。元の表示許可はそのまま更新できる。
- R2 should。使用済み連携値の上限を実SSHのrealmごとに分ける。終了した実realmと期限切れの記録を回収する。二巡後の修正は横断点検と最終レビューでも確認する。

Bの実Unixブリッジと通常管理WSで、別Origin、実realm、連携値、表示IDを個別に拒否した。照会中のUnwatchと実run終了はどちらも照会・ヘルパーWSが終了し、同じログインの別WSはpingに応答した。UUIDだけでのattachとrealmごとの上限をそれぞれ外すと、保護された表示へのattachまたは独立realmでの採用が誤って変化し、対応する試験が失敗した（`/tmp/soda-native-preview-remote-t2-bound-negative.log`、`/tmp/soda-native-preview-remote-t2-realms-negative.log`）。負対照の変更は元ファイルとのバイト比較で復元した。

復元後の実ブリッジ3件は全件成功した（`/tmp/soda-native-preview-remote-t2-confirmed.log`）。上限の試験で同一WSの通常の20件/秒に触れたため、連携記録の上限まで到達するよう送出間隔を直して再検証した。
