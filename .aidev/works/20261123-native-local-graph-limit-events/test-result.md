# 検証 · ローカル連携の自動上限到達

固定対象は `aee33c3b306c02e543d4dd98913863937d710307`。実際のLinux PTY、通常の管理セッション、そのWebSocketの同期書込み境界で確認した。Codexの画面と入力を読み取るフィクスチャは隔離して起動した。

- AC1。上限に達する予約が保存済みでも、本文の後のEnterが処理されるまで通知がないことを確認した。実PTYに0バイトで枠を返した場合は到達0件、本文だけの部分書込みと実書込み後の確認消失では保存枠1個・配送結果1件・到達1件。完全配送と承認待ち通知も、同じ線と上限の情報を送った。明示的な再開後に次の配送では新しく一回通知された。再起動で上限による停止を読み込んだときは通知がなく、履歴は空だった。
- AC2。二つの実WebSocketで別の登録IDの同じ線・上限を受け取った。片方は配送履歴も購読し、もう片方は到達だけ購読した。登録応答を保留した間に固定フィクスチャから渡した到達は、応答後に届いた。通知の送信直前に元の線を変更・削除した場合と、通常セッションをログアウトした場合は、待ち枠の到達が送られなかった。別機器の端末接続で登録と解除を拒否した。
- AC3。遅い登録の有界枠を固定イベントであふれさせ、対応する登録IDの欠落を一回受けた。健康な接続は受信を続け、同じ接続の履歴購読も維持した。再登録したIDで次の到達が出た。実PTYで受け取った本文とEnter、管理の履歴、公開設定と上限の情報を照合した。

## 固定コミットの外部起動確認

独立した作業ツリーの `aidev smoke` は終了0。Domain 43件とサーバー54件の計97件が通過した。配布用の `soda` と `sodactl` をreleaseでビルドし、固定バイナリで本物のPTY、上限の管理通知、CLIの構成と履歴を照合した。固定応答によるCLIの境界も通過した。

T2の最初の試行では、重複登録を検査する試験が現行の `capacity` ではなく `busy` を期待していた。試験を現行のエラー名に修正した。固定コミットの外部起動確認で管理WSの二つの新しい試験と既存の履歴試験、実ブリッジの登録拒否が通過した。

## 負の対照

外部作業ツリーで試験用の変更をビルドし、二つの条件を個別に有効にした。保存済みの予約だけで通知した場合、本文が送られEnterを待っている間の通知を実WSが検出した。送出直前の線のgateを外した場合、保留した後で設定を変えた線の通知を実WSが検出した。どちらも該当する試験は終了101だった。

```text
---- runtime::ws::graph::tests::graph_limit_reaches_two_current_sockets_after_enter_and_again_only_after_reset stdout ----
thread 'runtime::ws::graph::tests::graph_limit_reaches_two_current_sockets_after_enter_and_again_only_after_reset' (3871282) panicked at crates/server/src/runtime/ws/graph/tests.rs:1742:5:
unexpected graph limit notification

exit=101

---- runtime::ws::graph::tests::graph_limit_reached_is_discarded_when_a_captured_notice_loses_its_line_or_session stdout ----
thread 'runtime::ws::graph::tests::graph_limit_reached_is_discarded_when_a_captured_notice_loses_its_line_or_session' (3871452) panicked at crates/server/src/runtime/ws/graph/tests.rs:1742:5:
unexpected graph limit notification

exit=101

```

外部作業ツリーを元のソースに戻して固定版を再ビルドした。上限の対象試験4件が通過し、製品・試験・起動設定に追跡差分がないことを確認した。
