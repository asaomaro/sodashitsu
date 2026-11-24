# 調査 · 通常管理接続にグラフの確定改訂を知らせる

## TypeScriptの既存処理

固定版176b20258b2082fa92b70abebc07e08e3023caefの packages/server/src/persist/GraphStore.ts:340 は、保存が終わった変更をリスナーへ伝える。packages/server/src/composeServer.ts:648 は通常のサーバーバスにその変更を配る。packages/web/src/store/graph.ts は読み取ったグラフと利用者の仮位置を別々に持つ。現行の配置と別画面の変更を両立する意味を保つ。

## 現在のRustの確定と管理

- crates/server/src/runtime/panes/hub.rs の publish_graph_links は確認済みファイルを読み取ったとき、通常保存に成功したとき、置換の結果が不明で既存の保持値を外したときに使われる。graph_arrangement_getで配置が新しく保存される場合もこの経路。確定前の既知の失敗はpublishを呼ばない。
- crates/domain/src/graph_links.rs の Documentは改訂を持つ。予約と配送結果には設定改訂が変わらない更新がある。新しい通知用に文書全体を取り出す必要はない。小さい改訂値だけを取り出す。
- crates/server/src/runtime/ws/graph/runs.rs は通常管理の物理接続と購読IDを持つ。登録応答を出した後にループへ戻る。既存の配送結果・上限は履歴を欠落時に扱うbroadcast。確定改訂も同じ接続上で登録するが、対象で必要なのは最新の値であり、記録はポイント・線の既存読取りが収める。
- crates/server/src/runtime/ws/publication.rs の queue_connection は物理送信の境界で現行grantを使う。資格のある接続からの購読を検証する例は panes/mod.rs の subscribe_graph_results と subscribe_graph_limits。端末役の別機器にローカル管理権限は渡さない。
- 既存の state_changed は通常のセッション文書を知らせる。配置と線の別の文書を保存しても常に同じセッション文書が変わるわけではない。配置・設定の改訂通知と、構成の変更の採用を区別する。

## 実接続を使う試験の注意点

既存のRust WS試験のreplyと scripts/native_ws.py のrequestは、目的の応答ID以外のイベントを先に捨てうる。登録の先着、未確定の通知が来ないこと、通知とACKの共存を調べる場面では、物理受信を順に読み、到着した登録応答・通知・端末コミットを検査する。端末描画コミットを受信したら通常どおりACKし、古い表示を誤って期限切れにしない。復元を待つ間も生のPTY入力の結果を確認する。現行のHubテスト制御はpause_next_graph_saveとwriter待ちを持つため、別々の接続から保存失敗と同時進行を起こせる。
