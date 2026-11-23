# 調査 · ローカル端末の承認待ちを知らせる

## A1 固定の発火と文面

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/graph/GraphEngine.ts::send` は、承認の線の元がまだ承認待ちであることを配送直前に確認し、指定された端末末尾を使う。 `packages/client-core/src/graph/message.ts::approvalNotice/cleanInfo/inlineName` の知らせるだけの文面は、元の表示名・ペインID・行数と整形した末尾を表示し、返答するのは利用者であることを記す。同じファイルの `buildTriggerText` は、承認待ちを条件とする通常トリガにも使われる。固定版の通知と返答依頼の条件は別になっている。

## A2 現在の所有者と発火決定

`crates/domain/src/graph_links/trigger.rs` は保持1秒を過ぎた現在の承認ラウンドから `Cause::Approval(n)` を1回だけ作る。解消・実行交代・現在の先が変わると、待機を破棄する。 `crates/server/src/runtime/panes/graph_delivery.rs` は完了条件の線だけを繋いでおり、Approval用の期限をループへ加える必要がある。 `graph_delivery/authority.rs` の書込み資格は実行・前面・端末の所有者と完了回を照合する。既存の `agents::GraphObservation` とPTY所有者の `graph_observed` は `approval_round` と同じ現在の実担当を得られる。

## A3 現在の配送とUI

`runtime/panes/graph_jobs.rs` の準備、枠の確定、実PTYの本文とEnter、枠を保持する条件、実結果の履歴を現在の承認の候補で利用する。 `crates/domain/src/graph_links.rs::reserve_completion` は完了線を限定している。対象を同じ線の現行規則と現在の許可済み通知の動作へ広げる。線の設定と通知の履歴の画面は今の Vue で扱える。通知と通常の承認待ちトリガは送信先へのプロンプトが対象。返答代理・監督のまとまり・別機器は別に受け入れる。

## A4 検証

固定版の真の承認待ちの画面に似せた既存の隔離PTYを使い、保持中の取消、同じ承認回の重複抑止、受け手が空く前後、元の承認解決・交代、本文または確定キーの前に解決が起きる順番を検証する。実際に受け手が読んだバイト、枠と履歴を通常の管理接続から照合する。

`agent-observation/src/tracker/timeline.rs` は現在の前面と現行の画面から承認ラウンドを確定する。Graphの1秒は、その番号が採用された観測から数える。端末の現在の画面が変わると、既存のGraph専用入力用像は出力位置・世代の条件を失う。Graphの承認条件にも現在ラウンドを要求し、所有者と実画面の両方を再検証できる。
