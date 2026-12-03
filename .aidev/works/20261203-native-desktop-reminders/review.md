# レビュー記録: 端末別リマインダー

## タスク点検ログ

- T1 R1: delegated、CHECK ok / FINDINGS 0。共有wire・サーバー・保存・認証・期限・実サーバー試験の差分を独立点検した。
- T1 初回のroot原因推定（後に否定）: 復元がInvalidStateになる原因をflat保存DTOと共有型のstrictの組合せと推定したが、修正後も失敗した。小さな同依存probeでは原型のroundtripが通り、16MiB指定が共通JSONの8MiB上限を超えることが真因と確定した。不要な専用deserializeは撤去し、現在形式を維持した。既存の復元テスト本文はbyte一致を確認した。[初回の実行結果](evidence/t1-server-v1.log) [conv:-]
- T1 実行検証でのroot指摘: 同一期日の6件を実APIで作ると、期日から2,207ms後に3件しか届かない。同周期の期限到達分を一回の保存にまとめる修正を適用した。[実測](evidence/t1-batch-reproduction-v1.log) [conv:-]
- T1 試験のroot指摘: 保存を保留して共有writerを保持した状態で、同writerを必要とするHTTP logoutの完了を待っていた。実AuthServiceのResetToken受付で同期的に失効を確認し、保存を解放してからreset完了を待つ試験に修正した。本体の認証方式は変更していない。[初回の実行結果](evidence/t1-server-v1.log) [conv:-]
- T1 R2: delegated、CHECK ok / FINDINGS 0。保存DTO・期限バッチの規則全体・試験の待ち合わせと実サーバー回帰の修正差分を独立点検した。R1/R2とも実行結果の確認はrootの責務。この時点の実行検証でも復元は失敗した。R2時点の推定を正しいという証拠にはしない。T1はまだ完了扱いにしない。

- T1 debug R1: まっさらなTerra mediumがJSON上限の不一致を指摘し、rootが直接コードと小さなrelease probeで確認した。8MiBの現行共通上限を採用し、全pendingの将来の到着を含むバイト枠を作成・復元時に確保する。実装contextを替えて修正した。上限2回のtaskcheckは再実行せず、変更した規則はroot実行・cross・最終レビューで確認する。[実probe](evidence/parse-probe-cargo-v1.log) [conv:-]
- T1 補助診断: 本体の状態処理と同期テストをそのまま取り出した小さなrelease診断では5件が通った。HTTP・所有者・実IOは含めず、正式なサーバー検証の代用にしない。同じ5件を正式実行時に二重計上しない。[診断結果](evidence/t1-model-probe-v3.log)

## 全体レビュー

全タスク完了後にcross、test、別コンテキストでの独立最終レビューを実施する。上のrootの実行指摘を独立taskcheckの発見数へ混ぜない。

- T1 最終root検証: protocol1/server8/既存関連23、通常release実API、復元と同一期日の固定成果物負対照が通過した。ソースfreeze・各binary・試験コードのhash/modeも一致。T1を完了扱いにし、T2/T3・cross・fresh finalを続ける。[実行記録](test-result.md)
