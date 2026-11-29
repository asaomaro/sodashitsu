# レビュー記録

## タスク点検ログ

- T1 R1: 指摘 0 件。private route、入力証明、結果分類、アプリ保護と既存経路を独立点検した。受入試験と負対照は主担当が継続する。
- [must][conv:-] T2 R1 `view/tab/tab_management.rs` の成功応答後に行う focus 比較と、接続が読む snapshot の間で選択変更を見逃す。/ 対応: 接続が実際に読んだ snapshot の focus を保持し、追加・終了後にそれを照合する。異なる場合は入力を解禁せず、最新状態を案内する。接続の同一 pane/run/layout でも focus が違う場合をテストへ追加した。修正差分は T2 R2 へ渡す。対応する正例と負対照の実行、cmp/hash/mode による復元、保存済みの同じ正例の再合格を確認。

- T2 R2: 指摘 0 件。接続 snapshot の focus 照合を再点検した。
- 関連回帰で固定/遠隔の未対応 MoveTab と同 read の通常入力消失を主担当が再現し修正した。変更前 main と同じ source hash の保存バイナリでも再現。修正前の単体失敗と、修正後の負対照・復元・保存正例の再合格を確認。追加差分は cross と独立最終レビューの対象。

- cross R1: 独立 Terra medium の読取り点検で must/should/nit 各 0 件。protocol/status と actor の適用境界・grant/proof、TUI の結果不明時の復帰と描画/入力境界、T2 R2 後に追加した D13 の固定/遠隔 MoveTab guard と実負対照・保存正例、fixture の隔離と観測、進捗 v1→v2 の remaining 1/12 = 3×1/36 を照合。実 Close Busy 未注入は記録済みの限界。最終レビューは別途実施する。

## 最終レビュー R1

- [should][conv:-] `evidence/verification.json` の counts.outside_smoke が pending、walkthrough.md が「追記する」のままで、formal-smoke.json/test-result.md の成功記録と一致しない。成功済みへ同期し、同じ9経路を unique 件数に加算しない説明を維持する。
- must 0 / should 1 / nit 0。実装の追加不具合なし。11 AC と133 unique の対応、MoveTab、接続 snapshot focus、厳密な応答と結果不明を確認。実 Close Busy の直接注入なし・他OS/遠隔編集の対象外を確認。

R1 対応: counts.outside_smoke と walkthrough.md を実際の成功記録に同期した。製品コード・fixture・固定候補は不変更。修正差分だけを独立再レビューへ渡す。

## 最終レビュー R2

独立 Terra medium が R1 の修正差分を再点検。R1 解消、追加 must/should/nit 各 0 件。起動確認成功の記録と133 unique・9再実行非加算が一致する。工程通算 must 0 / should 1 / nit 0、残指摘 0。
