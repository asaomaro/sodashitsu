# レビュー · 同条件でLinuxの端末出力負荷を測る

## タスク点検ログ

- T2。実Node TUIは隣り合う文字の間にもカーソル移動を出力し、末尾の全字が同じ行に表示されても、生データの連続バイト照合は失敗した。カーソル移動を許し同期描画の解除を観測し、同じデータを外側VTとして再現して文字列を照合した。負対照 `/tmp/soda-paired-load-adapters-node-diagnostic.log`、修正後の両版 `/tmp/soda-paired-load-adapters-r2.log`。
