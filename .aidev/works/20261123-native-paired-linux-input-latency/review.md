# レビュー · Linux端末の打鍵から表示までを比較する

## タスク点検ログ

- T2。固定Node版では通常打鍵がタブのサイズ権限を移す。実試験で先頭ペインの打鍵と対応画面を観測した後、寸法の維持条件で失敗した。既存の補助WSで `pane.attach` の寸法固定を使い、両版とも入力前後の寸法を照合する。負対照 `/tmp/soda-paired-input-latency-adapters.log`。
  修正後は実1・9・32ペインの両版すべてで、外側の3打鍵、同じ選択ペインの応答、元の寸法を確認した。記録 `/tmp/soda-paired-input-latency-adapters-r2.log`。独立点検の指摘0件。
