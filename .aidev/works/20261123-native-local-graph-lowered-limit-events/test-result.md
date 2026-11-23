# 検証 · 保存で上限を下げた線の通知

固定製品コミット `2fc389ebdd06ce3773a846acde36349f68147704`。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の上限到達と、保存元だけの通知抑止を参照した。

- AC1。実PTY二配送の本文とEnterを確認して上限を下げ、確定保存まで通知が出ないことを観測した。上限到達済みの再編集、増加と不変、個別停止、改訂競合、保存失敗と成否不明、再起動から新しい通知を作らなかった。全体停止時に線単体が上限に達した保存は通知した。実PTYの結果を確定処理へ渡す時点を保留し、保存から通知を出さず、返金なら以前の使用枠に戻り、書込みありなら新しい上限で自動到達を一度知らせた。
- AC2。保存を実行した物理接続で通知を抑止し、同じ認証の別接続で同じ線と上限を受け取った。送出の保留を利用し、別の線の編集では通知が届き、同じ線の規則変更、端点削除、接続資格の失効では届かなかった。別の自動通知と履歴の購読を実行した。
- AC3。隔離Linuxの配布バイナリとChromiumの三画面で、物理PTYの一配送と確定履歴を確認した。保存元は既存応答で停止を表示し通知0件、開いている別画面は通知1件と描画・管理欄の停止、閉じた画面は通知1件と追加設定取得0件だった。閉じていた画面を開くと通常の初回取得で現在の停止を表示した。

## 負の対照

別作業ツリーの固定候補で、未決の確保枠を確定使用数から除かない場合と、保存元の物理接続を除外しない場合を個別に実行した。必要な通知がなくなることと、保存元にも誤った通知が生じることをそれぞれ検出した。どちらもRustの対象試験は終了101。実行後に変更したソースを固定候補とバイト比較した。

```text
---- graph_links::tests::lowering_a_limit_discounts_only_the_current_pending_slot stdout ----

thread 'graph_links::tests::lowering_a_limit_discounts_only_the_current_pending_slot' (4090313) panicked at crates/domain/src/graph_links/tests.rs:762:5:
assertion `left == right` failed
  left: []
 right: [LoweredLimit { link_id: 15cc0ecf-fdf3-47e4-8596-364cad11d57c, limit: 1, awaiting: None }]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


---- runtime::ws::graph::tests::lowered_graph_limit_follows_durable_save_and_excludes_its_physical_origin stdout ----

thread 'runtime::ws::graph::tests::lowered_graph_limit_follows_durable_save_and_excludes_its_physical_origin' (4093420) panicked at crates/server/src/runtime/ws/graph/tests.rs:1742:5:
unexpected graph limit notification
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
```

## 固定コミットの外部起動確認

通常のデバッグ情報付き試験バイナリは、一時オブジェクトの書込みでディスク残量を使い切った。今回のビルドの一時オブジェクトを回収し、サーバーの試験バイナリのみデバッグ情報を生成せずリンク時にも除去する指定で再実行した。配布バイナリは通常のreleaseビルドで生成した。

固定外部作業ツリーの `aidev smoke` は終了0。Domain 46件、サーバーの通常グラフ25件と承認待ち6件、Vitest 43ファイル637件、配布サーバーの実Chromium 20件で計734件通過した。再生成したVueの配布ファイルと固定コミットの一致を確認した。Rustの実試験と実Chromiumで使ったサーバーを別々にビルドした。
