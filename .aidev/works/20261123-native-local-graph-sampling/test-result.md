# 検証 · ローカルグラフの自動観測

固定製品差分 `12b81534`。Linuxで通常の管理WebSocketと実PTYを使った。HTTP/WSのメッセージは従来の構成操作を使い、観測結果の出所は各runの実行所有者に置いた。

- AC1。通常の認証とGraph保存で、トリガと承認代理の確定前後・停止・再読取りを比較した。保存失敗は旧設定を維持し、保存結果不明は全端点を無効化した。再取得で復旧し、runの停止と新runの開始、片端を閉じて残る端点も確認した。保存済みの別起動は対象のrunを開始すると観測を始め、破損した設定でも通常観測とキー入力を使えた。遠隔の設定・読取りの拒否、監督・無関係な端点・Appの除外も確認した。
- AC2。実PTYに既知のCodex画面の待機、作業中、待機を出し、担当を保ったまま完了番号を0から1へ進めた。閲覧用WSを閉じ、通常のHTTPログアウト後も画面を変更せず3秒以上先の結果を得た。旧世代の実採取を止めた状態で設定を停止し再開し、旧状態の再使用を防いだ。並行した別PTYの通常観測と入力は成功した。
- AC3。250msの境界、候補の重複排除、受付拒否に相当する順序、設定切替での間隔維持、対象0で期限がないことを単調時刻の試験で確認した。自動採取の物理終了を1秒の期限より長く止めたとき、共有枠を使った別端点の通常観測は成功したが、自動の実読取りは増えず、共有Leaseの専用枠は物理終了まで残った。解除後は現在のrunを取得した。
- AC4。固定版で既存の通常所有者の試験群と通常のグラフ操作を含めて確認した。保存遅延、橋渡し資格、run交代、入力、観測不明、期限と所有の回帰も含む。

## 負の対照

独立作業ツリーで自動の物理枠を1件から2件へ変更し、保留中の他の自動取得が増えた。計2件を期待したアサーションは4件を検出し、試験は終了コード101で失敗した。それとは別に管理設定から自動取得を実PTY所有者へ渡すコードを抑止し、通常の入力で描いた初回の待機画面を自動取得できず、試験が期限で終了コード101となった。両条件を戻して製品差分と比較した。 [生の検証ログ](evidence/graph-sampling-validation.tar.gz)

## 独立起動確認

サーバーはグラフ19件と通常所有者28件。うち4件は双方に含まれ、サーバーの重複なし43件と観測crate59件が成功した。

```text
$ ./scripts/aidev smoke 20261123-native-local-graph-sampling
smoke: 20261123-native-local-graph-sampling
test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 1217 filtered out; finished in 4.58s
test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 1208 filtered out; finished in 5.43s
test result: ok. 59 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.90s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
smoke: pass (exit 0)
```

設定した端点だけを250ms間隔で順に選ぶため、対象が多い場合に全端点の5秒以内の再取得は保証しない。失効した状態は採用しない。連携の実配送、履歴、別機器とLinux以外は後続。
