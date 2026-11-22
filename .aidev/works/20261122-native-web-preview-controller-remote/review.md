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

### T3

- R1 must。Bの管理チャネルでEOFを受けたらAの開始成功をすぐ止める。ゲートを回収開始前に閉じ、保留中の実送信は同じmux内の対象チャネルの状態を再確認する。
- R1 should。照会を伴わない直接開始でも、Bで表示許可を失った後は同じ `view_id` に新しい連携値を発行する。B側の補助割当てだけが終わった場合は現行表示の照会で区別する。
- R2の残指摘は0件。

Aの実管理TCPとBの実Unixブリッジを使い、現在のB表示だけを選択し、Bの表示解除でAの確認待受が閉じることを確認した。直接開始のB表示を解除し、同じ `view_id` に別の連携値が発行されることも確認した。Aの最初の物理送信を保留し、Bの表示解除を観測して回収をさらに保留した状態では、古い開始成功を送れなかった。確認を外すと旧成功が届き、Bへの再照会を外すと連携値が再発行されなかった（`/tmp/soda-native-preview-remote-t3-send-negative.log`、`/tmp/soda-native-preview-remote-t3-rebind-negative.log`）。負対照の変更は元ファイルとのバイト比較で復元した。

復元後は遠隔6件すべてが成功した（`/tmp/soda-native-preview-remote-t3-confirmed.log`）。既存ローカル16件の初回並行実行で、停止後のポートでTCP接続が一度成功する結果が出た。単独再実行と既存16件の再実行では再現しなかった（`/tmp/soda-native-preview-controller-t3-local-retry.log`、`/tmp/soda-native-preview-controller-t3-shared-retry.log`）。

### T4

接続先の管理チャネルに `preview_helper_readiness` がなく、Chromiumによる表示許可の確認に失敗した。接続先の制限付きヘルパー経路に準備完了の通知を登録し、配布バイナリで同じ操作を再実行した。実OpenSSH・ChromiumでPOST・SSE・テキストとバイナリのWebSocket、Bの23接続の回収とB2の維持、物理切断と新しいSSH世代での再表示を確認した（`/tmp/soda-native-preview-remote-t4-shipping.log`、`/tmp/soda-native-preview-remote-t4-rebuild.log`）。

### 横断点検 R1

- should。Bへの再照会で有効性が変わったと明示された場合に限って連携値を撤回する。接続の一時障害と容量エラーは同じ表示での再試行を許す。
- must。配布版のSSEについて上流ソケットの終了を確認する。証明の消費・開始失効・共通枠の観測は、すでに確認した範囲と未確認の条件を区別して記録する。

同じ操作WSでローカル4件とBの4件を開始した。Bの表示を解除し実リスナーの終了を保留すると、9件目が引き続き容量不足となった。回収を解放した後は9件目を受け付け、古いTCP待受は接続を拒否した。開始成功の物理書込みを保留して、Bのrun終了と接続切断、Aのログアウトと操作WS終了も個々に確認した。

配布版の独立試験で、現在のBのrun・PID・子プロセス集合と実PTYの応答を開始前後で照合した。同時の直接開始と証明の並行消費を検証し、同じB接続の上流SSE・WSを別々に観測した。Bの物理切断・表示解除・run終了、Aの操作WS終了・ログアウトを個別に行い、関係する上流SSEとWS、Aの該当待受を回収した。別のAアプリとAのPTYは継続した（`/tmp/soda-native-preview-remote-live-all-r2.log`）。

最初の容量試験の保留点は、RPC所有タスクが先に終了すると取り消される位置にあった。既存のゲートウェイの保留点で実TCPリスナーを保持するよう修正した（`/tmp/soda-native-preview-remote-cross-r2.log`、`/tmp/soda-native-preview-remote-cross-confirmed.log`）。Bのマーカーの初回確認では端末出力を購読しておらず、購読を追加した（`/tmp/soda-native-preview-remote-live-all.log`）。

### 横断点検 R2

- must [conv:-]。Bのattach応答を出す前に失効する境界を別に試す。実OpenSSHで切断前に別の証明を取得し、再接続後に旧経路と新経路の両方でその証明を拒否することを観測する。受理済みの新しい証明も時間を分けて再提出する。標準スモーク自体で2/8・32件の共通枠の試験を起動する。

初回の外部worktreeでは遠隔8件とChromium/OpenSSHの管理経路が成功した。続く手動経路は終了済みポートの確認で単一のTCPタイムアウトを受け、再試行を待たずに終了した。接続拒否を観測するまでポーリングを続ける（`/tmp/soda-native-managed-preview-final-smoke.log`）。

Bのattachが採用された直後、まだBのreplyをキューへ入れる前に処理を保留し、Bのrun停止で古いA開始成功を送れないことを確認した。後段のA送信の保留とは別の観測点で、実ブリッジを使う遠隔8件に含めた（`/tmp/soda-native-preview-remote-attach-r3.log`）。実OpenSSHとChromiumの管理経路では、旧SSH接続中に取得した未使用の証明を再接続後に旧経路と新経路に提出して拒否を確認した。新しい証明の並行消費と、後続要求での再提出の拒否も確認した（`/tmp/soda-native-preview-remote-proof-r3.log`）。

## R1 · 最終独立レビュー

- [must] Bの初回Watch後、Aの最初の照会または開始前にBで解除を行うと、同じ画面IDを使った再許可に前の値が返る。Bで退役が確定した組をAでも退役させ、誤った表示IDと通信の一時失敗では現行値を維持する。 [conv:-]
- [should] 連携値の期限を最終ゲートを取得した後に確認する。期限と等しい時点でも公開のコールバックが呼ばれないことを観測する。 [conv:-]
- [should] 混在する確認2件と全体32件の枠を実ループバック待受で埋め、1件の回収を保留した間の拒否と、物理回収後の再受付を確認する。 [conv:-]

最初の照会と最初の起動を別々に試した。誤った表示IDではAの発行済み値を維持し、Bでかつて採用された表示との完全一致には退役を明示して、同じ画面IDで新しい連携値と表示IDを取得できた。期限との等号では公開コールバックが呼ばれなかった。実Bの15件とAの17件で、同じ操作WSの3件目と全体33件目を拒否した。Bの確認を取り消してAの実待受の終了を保留すると枠は埋まったままで、再接続できた。回収を解放するとそのポートは接続を拒否し、新しい確認を受け付けた（`/tmp/soda-native-preview-review-r1-retry.log`）。

## R2 · 修正の独立再レビュー

固定候補 `9154fa11` で、実ブリッジ11件、共通枠の表1件、実OpenSSH・Chromiumの管理と手動の経路は通過した（`/tmp/soda-native-preview-fixed-9154fa11.log`）。

- [should] Bの照会が成功した直後から、Aの確認待受の開設・公開までの間にBが終わる場合も再照会する。Bが対象の退役を確認した時点でのみAの連携値を閉じる。 [conv:-]
- [should] 起動8枠の物理回収試験を全体32枠まで拡張し、33件目の要求を実待受の回収完了まで拒否する。 [conv:-]

実ブリッジでB照会後・Aの確認待受開設前を保留してBの表示を解除し、古い成功が届かず、同じ画面IDで新しい連携値を取得した。実ヘルパーを4操作WSからA17件とB15件起動し、独立した5番目の操作WSで33件目の拒否を観測した。B上流の回収でAの実TCP待受の終了を保留しても拒否は継続し、解放後には旧待受が閉じ、別操作WSの要求が成功した。関連11件が成功した（`/tmp/soda-native-preview-review-r2.log`）。同ログで出た試験の不要な可変宣言は取り除いた。

## R3 · 修正の独立再レビュー

- [should] Bの照会後から待受開設前までの回帰試験で、修正を外した場合の生出力を記録する。 [conv:regression-negative-control]

待受開始失敗時の再照会だけを一時的に外すと、旧連携値の再発行で対象の試験が失敗した。ソースの一致をバイト比較で確認し、生出力を検証記録に残した。独立再確認で残指摘0件。候補 `28df0af2` の外部リリースと実OpenSSH・Chromiumの4コマンドは成功した。
