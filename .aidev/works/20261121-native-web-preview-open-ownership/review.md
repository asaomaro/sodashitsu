# 独立点検 · 開発Webアプリの準備依頼

## Requirements

R1 should 3。25秒の起点と枠の保持、取得済み依頼を再び渡さないことと空の成功、回線切断前にBで現行IDを観測して新scopeで照会する手順を明記した。

Requirements R2の残指摘は0件。

## Design

R1 should 4。既存のAppの必須項目、Bの同一物理peerを共有する別realm、Hubで取得済みに変える時点と応答喪失、停止済みと管理ポートの拒否を明記した。

Design R2の残指摘は0件。

## Architecture

R1 should 3。受付ガードの順番、元WSの取消を確定するときの失効ゲートと枠回収、Bの実muxの最初の物理書き込み直前を明記した。

Architecture R2 should 1。準備は依頼元WS、取得は取得を呼び出したヘルパーWSが受付ガードを持つことを明記した。

Architectureの修正箇所の再確認は残指摘0件。

## Tasks

R1 should 3。複数表示先でのID省略と明示、準備と取得で応答を個別に失う試験、物理書込み前に取得する3個の旧IDと再接続での操作を明記した。

Tasks R2の残指摘は0件。
